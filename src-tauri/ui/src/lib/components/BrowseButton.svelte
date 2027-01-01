<script lang="ts">
  /**
   * The one way to name a file the app reads or writes: a native dialog, shown by the backend.
   * It hands out a token and the file's name, never its path.
   */
  import { errorMessage } from "../api";
  import { pickFile, type FileFilter } from "../fileDialog";
  import type { PickedFile } from "../types";

  interface Props {
    /** `save` asks where to write a new file; `open` picks an existing one. */
    mode: "open" | "save";
    /** The dialog's title, such as "Save backup". */
    title: string;
    /** The label of the field. */
    label: string;
    placeholder: string;
    /** The file name a save dialog starts with. */
    defaultName?: string;
    filters?: FileFilter[];
    file: PickedFile | null;
    /** Describes the field, by element id. */
    describedBy?: string;
    onPick: (file: PickedFile) => void;
  }

  let { mode, title, label, placeholder, defaultName, filters, file, describedBy, onPick }: Props = $props();

  const uid = $props.id();
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function browse() {
    busy = true;
    error = null;
    try {
      const picked = await pickFile(mode, { title, defaultName, filters });
      if (picked) onPick(picked);
    } catch (failure) {
      error = errorMessage(failure);
    } finally {
      busy = false;
    }
  }
</script>

<div class="field">
  <label for={`${uid}-file`}>{label}</label>
  <div class="inline-form">
    <input
      id={`${uid}-file`}
      value={file?.displayName ?? ""}
      readonly
      {placeholder}
      aria-describedby={describedBy}
    />
    <button type="button" disabled={busy} onclick={browse} aria-label={`${title}: browse`}>Browse…</button>
  </div>
  {#if error}<span class="field-error" role="alert">{error}</span>{/if}
</div>
