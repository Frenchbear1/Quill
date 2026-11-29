export const commands = {
  async copy(quill) {
    const names = quill.selection().map((p) => p.split(/[\\/]/).pop());
    await navigator.clipboard.writeText(names.join("\r\n"));
    quill.toast(`Copied ${names.length} name${names.length === 1 ? "" : "s"}`, "success");
  },
};
