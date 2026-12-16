<script lang="ts">
  import { onMount } from "svelte";
  import {
    applyPreset,
    buildId,
    deletePreset,
    modelCatalog,
    readKey,
    recordPaths,
    saveJournal,
    saveKey,
    saveLocale,
    saveModel,
    savePreset,
    setupState,
  } from "../lib/api";
  import { defaultSelection, findSelection, type ModelRow } from "../lib/catalog";
  import { locale, t } from "../lib/i18n";
  import { perf, type PerfReport } from "../lib/perf";
  import type { ModelCatalog, RecordPaths, SetupState } from "../lib/protocol";
  import ModelPicker from "./ModelPicker.svelte";

  let {
    workspace,
    onClose,
    onReconnect,
  }: {
    workspace: string;
    onClose: () => void;
    onReconnect: () => Promise<string | null>;
  } = $props();

  /// The persisted connection, so the save button can tell an edited form
  /// from an untouched one.
  type FormSnapshot = {
    kind: string;
    providerId: string;
    baseUrl: string;
    model: string;
    context: number | null;
    searchUrl: string;
  };

  let setup = $state<SetupState | null>(null);
  let saved = $state<FormSnapshot | null>(null);
  /// The settings were written but the workspace has not picked them up yet.
  /// Keeps Save available as a retry when the reconnect is refused.
  let pendingApply = $state(false);
  let catalog = $state<ModelCatalog | null>(null);
  let catalogLoading = $state(true);
  let catalogRefreshing = $state(false);
  let catalogError = $state<string | null>(null);
  let selectedProviderId = $state("");
  let selectedModelId = $state("");
  let manual = $state(false);
  let providerKind = $state("openai-compatible");
  let baseUrl = $state("");
  let modelName = $state("");
  /// The manual endpoint's context capacity; empty keeps the profile's.
  let manualContext = $state("");
  /// Which keychain slot a manual endpoint reads. Two self-hosted services
  /// can keep different keys; a catalog provider always uses its own id.
  let keySlot = $state("");
  /// The name typed for "save this connection as a preset".
  let presetName = $state("");
  /// What the key field holds now. `null` means untouched: the field is empty
  /// while hidden and shows the stored key once the eye toggle reveals it.
  let keyDraft = $state<string | null>(null);
  /// The key read back from the OS keychain for the slot on screen, fetched
  /// only when the eye toggle asks for it. `null` means not read yet.
  let storedKey = $state<string | null>(null);
  /// A SearXNG base URL, the last web-search backend after the model's own.
  let searchUrl = $state("");
  /// Where the per-turn records go (ADR 0063), and the two paths that setting
  /// resolves to for the open project.
  let journalMode = $state("project");
  let journalPath = $state("");
  let recordFiles = $state<RecordPaths>({ log: "", progressDir: "" });
  let revealKey = $state(false);
  let busy = $state(false);
  /// Saving and reconnecting are two visible steps: the button says which one
  /// is running instead of looking inert during a slow reconnect.
  let phase = $state<"idle" | "saving" | "reconnecting">("idle");
  let loading = $state(true);
  let error = $state<string | null>(null);
  /// The build this process runs, asked once on open (ADR 0084).
  let build = $state("");
  /// What the window spent its time on. Read on open and on demand: after a
  /// freeze the only useful evidence is what was counted while it happened.
  let diagnostics = $state<PerfReport | null>(null);
  function refreshDiagnostics(): void {
    diagnostics = perf.report();
  }
  function resetDiagnostics(): void {
    perf.reset();
    refreshDiagnostics();
  }
  function diagMs(ms: number): string {
    return ms >= 1000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms)} ms`;
  }
  let slowTimers = $derived(
    Object.entries(diagnostics?.timers ?? {})
      .sort((a, b) => b[1].totalMs - a[1].totalMs)
      .slice(0, 6),
  );
  let busyCounters = $derived(
    Object.entries(diagnostics?.counters ?? {})
      .sort((a, b) => b[1] - a[1])
      .slice(0, 8),
  );

  let selectedProvider = $derived(
    catalog?.providers.find((provider) => provider.id === selectedProviderId) ??
      null,
  );
  let selectedModel = $derived(
    selectedProvider?.models.find((model) => model.id === selectedModelId) ?? null,
  );
  let manualMatchesSelection = $derived(
    !!selectedProvider &&
      providerKind === selectedProvider.kind &&
      baseUrl === selectedProvider.baseUrl &&
      modelName === selectedModelId,
  );
  let activeProviderId = $derived(
    manual
      ? manualMatchesSelection
        ? selectedProviderId
        : "custom"
      : selectedProviderId,
  );
  let activeProviderName = $derived(
    manual
      ? manualMatchesSelection
        ? (selectedProvider?.name ?? "")
        : kindLabel(providerKind)
      : (selectedProvider?.name ?? ""),
  );
  let activeProviderKind = $derived(
    manual ? providerKind : (selectedProvider?.kind ?? ""),
  );
  let activeBaseUrl = $derived(
    manual ? baseUrl : (selectedProvider?.baseUrl ?? ""),
  );
  let activeModel = $derived(manual ? modelName : selectedModelId);
  let activeKeySlot = $derived(
    manual ? keySlot.trim() || "custom" : activeProviderId,
  );
  let hasKeyForSelection = $derived(
    !!setup?.keyProviders?.includes(activeKeySlot),
  );
  let presets = $derived(setup?.presets ?? []);
  let activePreset = $derived(setup?.activePreset ?? null);
  let activePresetName = $derived(
    presets.find((preset) => preset.id === activePreset)?.name ?? "",
  );
  let draftKey = $derived((keyDraft ?? "").trim());
  let shownKey = $derived(keyDraft ?? (revealKey ? (storedKey ?? "") : ""));

  /// Empty means "use the profile's window"; a non-empty value must be a
  /// positive integer.
  function manualContextValue(): number | null {
    const text = manualContext.trim();
    if (!text) return null;
    const value = Number(text);
    return Number.isInteger(value) && value > 0 ? value : null;
  }

  let dirty = $derived(
    pendingApply ||
      (saved !== null &&
        (draftKey !== "" ||
          activeProviderKind !== saved.kind ||
          activeProviderId !== saved.providerId ||
          activeBaseUrl !== saved.baseUrl ||
          activeModel !== saved.model ||
          (manual && manualContextValue() !== saved.context) ||
          searchUrl.trim() !== saved.searchUrl)),
  );

  /// A backend command that never answers (a restart, a stuck command) must
  /// not leave the panel spinning forever; the error names the retry.
  function withTimeout<T>(
    promise: Promise<T>,
    ms: number,
    message: string,
  ): Promise<T> {
    return Promise.race([
      promise,
      new Promise<T>((_, reject) =>
        setTimeout(() => reject(new Error(message)), ms),
      ),
    ]);
  }

  onMount(async () => {
    refreshDiagnostics();
    // The records say which build wrote them, but only once a turn has written
    // one; the process itself cannot be asked from outside.
    buildId()
      .then((value) => (build = value))
      .catch(() => {});
    // The model list does not depend on the setup state, so it starts first;
    // a slow or restarting backend cannot hold the picker hostage.
    const catalogTask = loadCatalog(false);
    try {
      const state = await withTimeout(
        setupState(),
        8000,
        "设置加载超时；请关闭后重试",
      );
      setup = state;
      // A custom endpoint is not in the catalog; keep the manual form open
      // instead of silently showing the catalog's default provider. A saved
      // manual endpoint alone is not enough: the current connection may have
      // moved to a catalog provider since.
      manual = state.providerId === "custom";
      saved = {
        kind: state.provider,
        providerId: state.providerId,
        baseUrl: state.baseUrl,
        model: state.model,
        context: state.modelContext ?? null,
        searchUrl: state.searchUrl ?? "",
      };
      searchUrl = state.searchUrl ?? "";
      journalMode = state.journalMode || "project";
      journalPath = state.journalPath ?? "";
      void refreshRecordPaths();
      providerKind =
        state.provider === "anthropic-compatible"
          ? "anthropic-compatible"
          : "openai-compatible";
      baseUrl = state.baseUrl;
      modelName = state.model;
      manualContext = state.modelContext ? String(state.modelContext) : "";
      keySlot = state.keySlot || state.providerId;
      const value = await catalogTask;
      if (value) applySelection(value, state);
      // The cached list is on screen; revalidate behind it when it is stale.
      if (value?.stale) void loadCatalog(true, state);
    } catch (cause) {
      error = errText(cause);
      catalogLoading = false;
    } finally {
      loading = false;
    }
  });

  async function loadCatalog(
    refresh: boolean,
    state: SetupState | null = setup,
  ): Promise<ModelCatalog | null> {
    if (refresh) catalogRefreshing = true;
    else catalogLoading = true;
    catalogError = null;
    try {
      const value = await withTimeout(
        modelCatalog(refresh),
        8000,
        "模型列表加载超时；请点刷新重试",
      );
      catalog = value;
      if (state) applySelection(value, state);
      return value;
    } catch (cause) {
      catalogError = errText(cause);
      if (!catalog) manual = true;
      return null;
    } finally {
      catalogLoading = false;
      catalogRefreshing = false;
    }
  }

  /// Picks a model from the catalog for the saved connection, or falls back
  /// to the manual fields when nothing matches.
  function applySelection(value: ModelCatalog, state: SetupState): void {
    if (manual) return;
    const current = findSelection(value, selectedProviderId, selectedModelId);
    if (current) return;
    const choice = defaultSelection(value, state, !state.model);
    if (choice) {
      choose(choice);
    } else if (!manual) {
      manual = true;
    }
  }

  function choose(row: ModelRow): void {
    selectedProviderId = row.provider.id;
    selectedModelId = row.model.id;
    manual = false;
    error = null;
  }

  function toggleManual(): void {
    if (manual) {
      manual = false;
      if (!selectedProvider && catalog && setup) {
        const choice = defaultSelection(catalog, setup, true);
        if (choice) choose(choice);
      }
    } else {
      const remembered = setup?.manual;
      if (remembered) {
        providerKind = remembered.provider;
        baseUrl = remembered.baseUrl;
        modelName = remembered.model;
        manualContext = remembered.context ? String(remembered.context) : "";
      } else {
        // Nothing has been saved by hand yet: an empty form with examples is
        // clearer than another provider's address pre-filled.
        providerKind = selectedProvider?.kind ?? providerKind;
        baseUrl = "";
        modelName = "";
      }
      // A key slot belongs to the endpoint, not to the panel: entering the
      // manual form from a catalog provider must not carry that provider's
      // slot over, or a self-hosted key would overwrite the catalog one.
      if (setup?.providerId !== "custom") keySlot = "custom";
      manual = true;
    }
    error = null;
  }

  // A revealed key belongs to the slot it was read for: changing the slot,
  // the provider or the list/manual mode hides it instead of showing one
  // endpoint's key under another endpoint's name.
  $effect(() => {
    if (activeKeySlot) {
      storedKey = null;
      keyDraft = null;
      revealKey = false;
    }
  });

  /// The eye toggle. A saved key is read from the OS keychain the first time
  /// it is asked for; a draft the user typed takes precedence over it.
  async function toggleReveal(): Promise<void> {
    if (revealKey) {
      revealKey = false;
      return;
    }
    if (!draftKey && hasKeyForSelection && storedKey === null) {
      try {
        storedKey = (await readKey(activeKeySlot)) ?? "";
      } catch (cause) {
        error = $t("settings.keyLookup", { message: errText(cause) });
        return;
      }
      if (!storedKey) {
        error = $t("settings.keyMissing");
        return;
      }
    }
    error = null;
    revealKey = true;
  }

  function kindLabel(kind: string): string {
    return kind === "anthropic-compatible"
      ? $t("wizard.model.anthropic")
      : $t("wizard.model.openai");
  }

  async function changeLocale(next: "zh" | "en"): Promise<void> {
    locale.set(next);
    try {
      await saveLocale(next);
    } catch (cause) {
      error = $t("wizard.error.save", { message: errText(cause) });
    }
  }

  /// The journal setting applies at once, like the permission override: it
  /// changes where the *next* turn writes, not what the current one does.
  async function changeJournal(mode: string): Promise<void> {
    journalMode = mode;
    await writeJournal();
  }

  async function writeJournal(): Promise<void> {
    error = null;
    try {
      await saveJournal(journalMode, journalPath.trim());
      await refreshRecordPaths();
    } catch (cause) {
      error = errText(cause);
    }
  }

  async function refreshRecordPaths(): Promise<void> {
    try {
      recordFiles = await recordPaths();
    } catch {
      recordFiles = { log: "", progressDir: "" };
    }
  }

  async function save(): Promise<void> {
    error = null;
    if (!manual && !selectedProvider) {
      error = $t("wizard.error.select");
      return;
    }
    if (!activeBaseUrl.trim() || !activeModel.trim()) {
      error = $t("wizard.error.model");
      return;
    }
    if (manual && manualContext.trim() && manualContextValue() === null) {
      error = $t("settings.contextError");
      return;
    }
    if (!hasKeyForSelection && !draftKey) {
      error = setup?.hasKey
        ? $t("settings.keyOther")
        : $t("settings.error.key");
      return;
    }
    busy = true;
    phase = "saving";
    try {
      if (draftKey) {
        await saveKey(draftKey, activeKeySlot);
        if (setup) {
          setup.hasKey = true;
          setup.keyProvider = activeKeySlot;
          if (!setup.keyProviders.includes(activeKeySlot)) {
            setup.keyProviders = [...setup.keyProviders, activeKeySlot];
          }
        }
        // The draft is now what the keychain holds, so the eye keeps showing
        // it if the reconnect below fails and the panel stays open.
        storedKey = draftKey;
        keyDraft = null;
      }
      await saveModel(
        activeProviderKind,
        activeProviderId,
        activeProviderName,
        activeBaseUrl,
        activeModel,
        manual ? manualContextValue() : (selectedModel?.context ?? null),
        activeKeySlot,
        searchUrl.trim(),
      );
      pendingApply = true;
      phase = "reconnecting";
      const reconnectError = await onReconnect();
      if (reconnectError) {
        error = reconnectError;
        return;
      }
      saved = {
        kind: activeProviderKind,
        providerId: activeProviderId,
        baseUrl: activeBaseUrl,
        model: activeModel,
        context: manual ? manualContextValue() : (selectedModel?.context ?? null),
        searchUrl: searchUrl.trim(),
      };
      pendingApply = false;
      onClose();
    } catch (cause) {
      error = $t("wizard.error.save", { message: errText(cause) });
    } finally {
      busy = false;
      phase = "idle";
    }
  }

  /// The preset list lives in the config, so it is re-read after every
  /// change instead of being mirrored here.
  async function refreshPresets(): Promise<void> {
    const state = await setupState();
    if (!setup) return;
    setup.presets = state.presets;
    setup.activePreset = state.activePreset;
  }

  async function createPreset(): Promise<void> {
    error = null;
    if (!presetName.trim()) {
      error = $t("settings.presetName");
      return;
    }
    try {
      await savePreset(presetName.trim());
      presetName = "";
      await refreshPresets();
    } catch (cause) {
      error = $t("wizard.error.save", { message: errText(cause) });
    }
  }

  async function removePreset(id: string): Promise<void> {
    error = null;
    try {
      await deletePreset(id);
      await refreshPresets();
    } catch (cause) {
      error = $t("wizard.error.save", { message: errText(cause) });
    }
  }

  /// Switching from the settings page closes it, the same way Save does.
  async function usePreset(id: string): Promise<void> {
    error = null;
    busy = true;
    phase = "reconnecting";
    try {
      await applyPreset(id);
      const reconnectError = await onReconnect();
      if (reconnectError) {
        error = reconnectError;
        return;
      }
      onClose();
    } catch (cause) {
      error = $t("wizard.error.save", { message: errText(cause) });
    } finally {
      busy = false;
      phase = "idle";
    }
  }

  function errText(cause: unknown): string {
    if (typeof cause === "string") return cause;
    if (cause instanceof Error) return cause.message;
    return String(cause);
  }
</script>

<div class="settings-layer">
  <button
    class="settings-backdrop"
    aria-label={$t("settings.close")}
    onclick={onClose}
  ></button>

  <div
    class="settings-panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="settings-title"
  >
    <div class="settings-head">
      <h2 id="settings-title">{$t("settings.title")}</h2>
      <button class="icon" onclick={onClose} title={$t("settings.close")}>
        ×
      </button>
    </div>

    <div class="settings-body">
      <section>
        <h3>{$t("settings.presets")}</h3>
        <p class="muted">{$t("settings.presetsHint")}</p>
        {#if activePresetName}
          <p class="hint">
            {$t("settings.presetsActive", { name: activePresetName })}
          </p>
        {/if}
        {#if presets.length === 0}
          <p class="hint">{$t("settings.presetsEmpty")}</p>
        {:else}
          <ul class="preset-list">
            {#each presets as preset (preset.id)}
              <li class="preset-row">
                <button
                  class="preset-main"
                  class:active={preset.id === activePreset}
                  onclick={() => usePreset(preset.id)}
                  disabled={busy}
                >
                  <strong>{preset.name}</strong>
                  <span>
                    {preset.rig} · {preset.providerName || preset.provider}
                    {preset.model}
                  </span>
                </button>
                <button
                  class="link"
                  onclick={() => removePreset(preset.id)}
                  disabled={busy}
                >
                  {$t("settings.presetDelete")}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="preset-create">
          <input
            bind:value={presetName}
            placeholder={$t("settings.presetName")}
            spellcheck="false"
          />
          <button class="ghost" onclick={createPreset} disabled={busy}>
            {$t("settings.presetSave")}
          </button>
        </div>
        <p class="hint">{$t("settings.presetSaveHint")}</p>
      </section>

      <section>
        <h3>{$t("settings.model")}</h3>
        <p class="muted">{$t("settings.modelHint")}</p>

        <div class="segmented" role="group" aria-label={$t("settings.model")}>
          <button
            type="button"
            class:active={!manual}
            onclick={() => {
              if (manual) toggleManual();
            }}
            disabled={busy}
          >
            {$t("model.modeList")}
          </button>
          <button
            type="button"
            class:active={manual}
            onclick={() => {
              if (!manual) toggleManual();
            }}
            disabled={busy}
          >
            {$t("model.modeManual")}
          </button>
        </div>

        {#if manual}
          <div class="manual-fields">
            <label>
              <span>{$t("wizard.model.protocol")}</span>
              <select bind:value={providerKind}>
                <option value="anthropic-compatible">
                  {$t("wizard.model.anthropic")}
                </option>
                <option value="openai-compatible">
                  {$t("wizard.model.openai")}
                </option>
              </select>
            </label>
            <label>
              <span>{$t("wizard.model.baseUrl")}</span>
              <input
                bind:value={baseUrl}
               
                placeholder={$t("wizard.model.baseUrlPlaceholder")}
                spellcheck="false"
              />
            </label>
            <label>
              <span>{$t("wizard.model.model")}</span>
              <input
                bind:value={modelName}

                placeholder={$t("wizard.model.modelPlaceholder")}
                spellcheck="false"
              />
            </label>
            <label>
              <span>{$t("wizard.model.context")}</span>
              <input
                bind:value={manualContext}
                placeholder={$t("wizard.model.contextPlaceholder")}
                inputmode="numeric"
                spellcheck="false"
              />
            </label>
            <label>
              <span>{$t("settings.keySlot")}</span>
              <input
                bind:value={keySlot}
                placeholder="custom"
                spellcheck="false"
              />
            </label>
            <label>
              <span>{$t("settings.search")}</span>
              <input
                bind:value={searchUrl}
               
                placeholder={$t("settings.searchPlaceholder")}
                spellcheck="false"
              />
            </label>
          </div>
          <p class="hint">{$t("settings.searchHint")}</p>
        {:else}
          <ModelPicker
            catalog={catalog}
            loading={catalogLoading}
            refreshing={catalogRefreshing}
            error={catalogError}
            selectedProviderId={selectedProviderId}
            selectedModelId={selectedModelId}
            onSelect={choose}
            onRefresh={() => loadCatalog(true)}
          />
        {/if}

        <label>
          <span>{$t("settings.key")}</span>
          <div class="key-row">
            <input
              type={revealKey ? "text" : "password"}
              value={shownKey}
              oninput={(event) => (keyDraft = event.currentTarget.value)}
              placeholder={hasKeyForSelection
                ? $t("settings.keySaved")
                : $t("wizard.key.placeholder")}
              autocomplete="off"
              spellcheck="false"
            />
            <button
              class="icon key-eye"
              type="button"
              onclick={() => void toggleReveal()}
              disabled={!hasKeyForSelection && !draftKey}
              title={revealKey ? $t("wizard.key.hide") : $t("wizard.key.show")}
              aria-label={revealKey
                ? $t("wizard.key.hide")
                : $t("wizard.key.show")}
              aria-pressed={revealKey}
            >
              {#if revealKey}
                <svg
                  viewBox="0 0 24 24"
                  width="16"
                  height="16"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  aria-hidden="true"
                >
                  <path
                    d="M17.94 17.94A10.94 10.94 0 0 1 12 19c-6.5 0-10-7-10-7a20.3 20.3 0 0 1 5.06-5.94"
                  />
                  <path
                    d="M9.9 4.24A10.9 10.9 0 0 1 12 5c6.5 0 10 7 10 7a20.4 20.4 0 0 1-3.17 4.44"
                  />
                  <path d="M1 1l22 22" />
                  <path d="M14.12 14.12a3 3 0 1 1-4.24-4.24" />
                </svg>
              {:else}
                <svg
                  viewBox="0 0 24 24"
                  width="16"
                  height="16"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  aria-hidden="true"
                >
                  <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z" />
                  <circle cx="12" cy="12" r="3" />
                </svg>
              {/if}
            </button>
          </div>
        </label>
        {#if hasKeyForSelection}
          <p class="hint">{$t("settings.keySavedHint")}</p>
        {/if}
        {#if manual}
          <p class="hint">{$t("settings.keyLocalHint")}</p>
        {/if}
      </section>

      <section>
        <h3>{$t("settings.journal")}</h3>
        <p class="muted">{$t("settings.journalHint")}</p>
        <div class="segmented">
          <button
            class:active={journalMode === "project"}
            onclick={() => void changeJournal("project")}
          >
            {$t("settings.journalProject")}
          </button>
          <button
            class:active={journalMode === "state"}
            onclick={() => void changeJournal("state")}
          >
            {$t("settings.journalState")}
          </button>
          <button
            class:active={journalMode === "custom"}
            onclick={() => void changeJournal("custom")}
          >
            {$t("settings.journalCustom")}
          </button>
        </div>
        {#if journalMode === "custom"}
          <div class="preset-create">
            <input
              bind:value={journalPath}
              placeholder={$t("settings.journalPathPlaceholder")}
              spellcheck="false"
            />
            <button class="ghost" onclick={() => void writeJournal()}>
              {$t("settings.journalApply")}
            </button>
          </div>
        {/if}
        <dl class="meta">
          <div>
            <dt>{$t("settings.journalLog")}</dt>
            <dd title={recordFiles.log}>{recordFiles.log || "—"}</dd>
          </div>
          <div>
            <dt>{$t("settings.journalProgress")}</dt>
            <dd title={recordFiles.progressDir}>{recordFiles.progressDir || "—"}</dd>
          </div>
        </dl>
      </section>

      <section>
        <h3>{$t("settings.language")}</h3>
        <div class="segmented">
          <button class:active={$locale === "zh"} onclick={() => changeLocale("zh")}>
            中文
          </button>
          <button class:active={$locale === "en"} onclick={() => changeLocale("en")}>
            English
          </button>
        </div>
      </section>

      <section>
        <h3>{$t("settings.data")}</h3>
        <dl class="meta">
          <div>
            <dt>{$t("settings.workspace")}</dt>
            <dd title={workspace}>{workspace}</dd>
          </div>
        </dl>
        <p class="hint">{$t("settings.sessionHint")}</p>
      </section>

      <section>
        <h3>{$t("settings.diagnostics")}</h3>
        <dl class="meta">
          <div>
            <dt>{$t("settings.diagnosticsBuild")}</dt>
            <dd title={build}>{build || "—"}</dd>
          </div>
        </dl>
        {#if diagnostics}
          <dl class="meta">
            <div>
              <dt>{$t("settings.diagnosticsUptime")}</dt>
              <dd>{diagMs(diagnostics.uptimeMs)}</dd>
            </div>
            <div>
              <dt>{$t("settings.diagnosticsStalls")}</dt>
              <dd>
                {diagnostics.stalls.count} · {diagMs(diagnostics.stalls.maxMs)}
              </dd>
            </div>
            {#each slowTimers as [name, stat]}
              <div>
                <dt>{name}</dt>
                <dd>
                  {stat.count}× · max {diagMs(stat.maxMs)} · {diagMs(stat.totalMs)}
                </dd>
              </div>
            {/each}
            {#each busyCounters as [name, value]}
              <div>
                <dt>{name}</dt>
                <dd>{value}</dd>
              </div>
            {/each}
          </dl>
        {:else}
          <p class="hint">{$t("settings.diagnosticsEmpty")}</p>
        {/if}
        <p class="hint">{$t("settings.diagnosticsHint")}</p>
        <div class="diag-actions">
          <button class="ghost" onclick={refreshDiagnostics}>
            {$t("settings.diagnosticsRefresh")}
          </button>
          <button class="ghost" onclick={resetDiagnostics}>
            {$t("settings.diagnosticsReset")}
          </button>
        </div>
      </section>

      {#if error}
        <div class="banner">{error}</div>
      {/if}
    </div>

    <div class="settings-foot">
      <button class="link" onclick={onClose}>{$t("settings.close")}</button>
      <button
        class="primary"
        onclick={save}
        disabled={busy || loading || !dirty || (!manual && !selectedProvider)}
      >
        {busy
          ? phase === "reconnecting"
            ? $t("settings.reconnecting")
            : $t("settings.saving")
          : $t("settings.save")}
      </button>
    </div>
  </div>
</div>
