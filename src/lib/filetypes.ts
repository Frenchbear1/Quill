import { extOf } from "./fmt";
import type { Entry } from "./api";

export type Kind =
  | "folder"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "code"
  | "doc"
  | "sheet"
  | "slides"
  | "pdf"
  | "text"
  | "app"
  | "font"
  | "disk"
  | "shortcut"
  | "design"
  | "book"
  | "data"
  | "file";

const groups: Record<Exclude<Kind, "folder" | "file">, string> = {
  image: "jpg jpeg png gif webp bmp tif tiff ico svg heic heif avif raw cr2 nef arw dng jfif",
  video: "mp4 mkv mov avi wmv webm m4v flv mpg mpeg 3gp ts mts",
  audio: "mp3 wav flac aac ogg m4a wma opus aiff mid midi",
  archive: "zip rar 7z tar gz tgz bz2 xz zst cab jar",
  code:
    "js mjs cjs ts tsx jsx py rs go c h cpp hpp cc cs java kt swift rb php lua dart r m scala sh bash zsh ps1 psm1 bat cmd vb sql html htm css scss sass less vue svelte astro json jsonc yaml yml toml xml ini cfg conf gradle makefile dockerfile",
  doc: "doc docx odt rtf pages wpd",
  sheet: "xls xlsx xlsm ods csv tsv numbers",
  slides: "ppt pptx odp key",
  pdf: "pdf",
  text: "txt md markdown log rst nfo srt vtt",
  app: "exe msi appx msix com scr",
  font: "ttf otf woff woff2 fon",
  disk: "iso img vhd vhdx dmg vmdk",
  shortcut: "lnk url",
  design: "psd ai fig sketch xd afdesign afphoto blend fbx obj stl 3mf",
  book: "epub mobi azw azw3 cbz cbr",
  data: "db sqlite sqlite3 mdb accdb parquet bak dat",
};

const byExt = new Map<string, Kind>();
for (const [kind, list] of Object.entries(groups)) {
  for (const e of list.split(" ")) byExt.set(e, kind as Kind);
}

export function kindOf(e: Pick<Entry, "n" | "d">): Kind {
  if (e.d) return "folder";
  return byExt.get(extOf(e.n)) ?? "file";
}

const kindLabel: Record<Kind, string> = {
  folder: "Folder",
  image: "image",
  video: "video",
  audio: "audio",
  archive: "archive",
  code: "file",
  doc: "document",
  sheet: "spreadsheet",
  slides: "presentation",
  pdf: "document",
  text: "text file",
  app: "application",
  font: "font",
  disk: "disk image",
  shortcut: "shortcut",
  design: "design file",
  book: "e-book",
  data: "data file",
  file: "file",
};

const languages: Record<string, string> = {
  js: "JavaScript",
  mjs: "JavaScript",
  ts: "TypeScript",
  tsx: "TypeScript React",
  jsx: "JavaScript React",
  py: "Python",
  rs: "Rust",
  go: "Go",
  c: "C source",
  h: "C header",
  cpp: "C++ source",
  cs: "C# source",
  java: "Java source",
  html: "HTML document",
  htm: "HTML document",
  css: "CSS stylesheet",
  json: "JSON file",
  md: "Markdown document",
  ps1: "PowerShell script",
  bat: "Batch file",
  cmd: "Windows command script",
  sh: "Shell script",
  exe: "Application",
  msi: "Windows Installer package",
  lnk: "Shortcut",
  url: "Internet shortcut",
  txt: "Text document",
  zip: "Compressed (zipped) folder",
  doc: "Word document",
  docx: "Word document",
  xls: "Excel spreadsheet",
  xlsx: "Excel spreadsheet",
  csv: "CSV file",
  ppt: "PowerPoint presentation",
  pptx: "PowerPoint presentation",
  pdf: "PDF document",
  jpg: "JPEG image",
  jpeg: "JPEG image",
  mp3: "MP3 audio",
  mp4: "MP4 video",
};

export function typeName(e: Pick<Entry, "n" | "d">): string {
  if (e.d) return "Folder";
  const ext = extOf(e.n);
  if (languages[ext]) return languages[ext];
  if (!ext) return "File";
  return `${ext.toUpperCase()} ${kindLabel[kindOf(e)]}`;
}

/** Colours for file-type badges; tuned to sit well on light and dark. */
export const kindColor: Record<Kind, string> = {
  folder: "var(--folder)",
  image: "#B65BD9",
  video: "#E0527A",
  audio: "#E08A2E",
  archive: "#A87A3D",
  code: "#2F8FD6",
  doc: "#3069D8",
  sheet: "#22995A",
  slides: "#D9622B",
  pdf: "#D93B3B",
  text: "#7C8494",
  app: "#4A5568",
  font: "#6D5BD0",
  disk: "#5A6B80",
  shortcut: "#4F7BD9",
  design: "#C9468F",
  book: "#B0743A",
  data: "#3E8E8E",
  file: "#8A90A0",
};

const imagePreview = new Set("jpg jpeg png gif webp bmp ico svg avif jfif".split(" "));
const videoPreview = new Set("mp4 webm m4v mov ogv".split(" "));
const audioPreview = new Set("mp3 wav ogg flac m4a aac opus".split(" "));
const textPreview = new Set(
  (groups.code + " " + groups.text + " csv tsv gitignore gitattributes editorconfig env license lock").split(" "),
);

export type PreviewKind = "image" | "video" | "audio" | "pdf" | "text" | "none";

export function previewKind(name: string): PreviewKind {
  const ext = extOf(name);
  if (imagePreview.has(ext)) return "image";
  if (videoPreview.has(ext)) return "video";
  if (audioPreview.has(ext)) return "audio";
  if (ext === "pdf") return "pdf";
  if (textPreview.has(ext) || ext === "") return "text";
  return "none";
}

/** Files whose real icon matters (apps, shortcuts), so we ask Windows for it. */
export const nativeIconExts = new Set("exe lnk url ico msi appref-ms scr cpl".split(" "));

/** Files Windows can thumbnail. */
export const thumbExts = new Set(
  "jpg jpeg png gif webp bmp tif tiff heic heif avif jfif mp4 mkv mov avi wmv webm m4v pdf psd".split(" "),
);

export const executableExts = new Set("exe msi bat cmd ps1 com".split(" "));

/** highlight.js language for a file name, if any. */
export function hljsLanguage(name: string): string | undefined {
  const ext = extOf(name);
  const map: Record<string, string> = {
    js: "javascript", mjs: "javascript", cjs: "javascript", jsx: "javascript",
    ts: "typescript", tsx: "typescript", py: "python", rs: "rust", go: "go",
    c: "c", h: "c", cpp: "cpp", hpp: "cpp", cc: "cpp", cs: "csharp", java: "java",
    kt: "kotlin", swift: "swift", rb: "ruby", php: "php", lua: "lua", sh: "bash",
    bash: "bash", zsh: "bash", ps1: "powershell", psm1: "powershell", bat: "dos", cmd: "dos",
    sql: "sql", html: "xml", htm: "xml", xml: "xml", svg: "xml", vue: "xml", svelte: "xml",
    css: "css", scss: "scss", less: "less", json: "json", jsonc: "json", yaml: "yaml",
    yml: "yaml", toml: "ini", ini: "ini", cfg: "ini", conf: "ini", md: "markdown",
    markdown: "markdown", dockerfile: "dockerfile", makefile: "makefile", r: "r",
    scala: "scala", dart: "dart", vb: "vbnet", gradle: "gradle", csv: "plaintext",
  };
  return map[ext];
}
