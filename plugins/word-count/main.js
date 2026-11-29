// A tiny example plugin for Quill.
// Every command receives `quill`, Quill's plugin API (see README).

export const commands = {
  async count(quill) {
    let words = 0;
    let lines = 0;
    for (const path of quill.selection()) {
      const text = await quill.readText(path);
      words += (text.match(/\S+/g) ?? []).length;
      lines += text ? text.split(/\r?\n/).length : 0;
    }
    quill.toast(`${words.toLocaleString()} words, ${lines.toLocaleString()} lines`, "success");
  },
};
