<script lang="ts">
  import type { Interaction } from "../lib/protocol";
  import { permissionLabel, t } from "../lib/i18n";

  let {
    interaction,
    answering,
    onAnswer,
    onReply,
    onDismiss,
    onCancel,
  }: {
    interaction: Interaction;
    answering: string | null;
    onAnswer: (option: string) => void;
    onReply: (text: string) => void;
    onDismiss: () => void;
    onCancel: () => void;
  } = $props();

  /// The user's own words. The kernel hands them to the model as the answer, so
  /// a question whose options all miss still has a way in.
  let other = $state("");
  let busy = $derived(answering !== null);

  function submitOther(event: SubmitEvent): void {
    event.preventDefault();
    const text = other.trim();
    if (!text || busy) return;
    onReply(text);
  }
</script>

<div class="permission">
  <div class="permission-kind">
    {interaction.kind === "permission_approval"
      ? $t("app.permission")
      : interaction.kind === "clarify"
        ? $t("app.clarify")
        : interaction.kind === "choice"
          ? $t("app.choice")
          : interaction.kind}
  </div>
  <div class="permission-prompt">{interaction.prompt}</div>
  {#if interaction.options.length > 0}
    <div class="permission-options">
      {#each interaction.options as option (option.id)}
        <button
          class:recommended={interaction.recommended === option.id}
          onclick={() => onAnswer(option.id)}
          disabled={busy}
        >
          {$permissionLabel(option.id, option.label)}
          {#if interaction.recommended === option.id}
            <span class="badge">{$t("app.recommended")}</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
  {#if interaction.kind !== "permission_approval"}
    <form class="permission-other" onsubmit={submitOther}>
      <input
        bind:value={other}
        placeholder={$t("interaction.otherPlaceholder")}
        aria-label={$t("interaction.other")}
        disabled={busy}
      />
      <button type="submit" disabled={busy || other.trim() === ""}>
        {$t("interaction.otherSend")}
      </button>
    </form>
  {/if}
  <div class="permission-dismiss">
    {#if interaction.kind !== "permission_approval"}
      <button
        class="ghost"
        title={$t("interaction.dismissHint")}
        onclick={onDismiss}
        disabled={busy}
      >
        {$t("interaction.dismiss")}
      </button>
    {/if}
    <button
      class="ghost"
      title={$t("interaction.cancelHint")}
      onclick={onCancel}
    >
      {$t("interaction.cancel")}
    </button>
  </div>
</div>
