// CodeMirror setup. This whole module (and every language) is loaded only
// when you first click Edit, so browsing stays as light as before.

import { basicSetup } from "codemirror";
import { EditorView, keymap } from "@codemirror/view";
import { Compartment, EditorState } from "@codemirror/state";
import { indentWithTab } from "@codemirror/commands";
import { HighlightStyle, LanguageDescription, syntaxHighlighting } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { tags as t } from "@lezer/highlight";

const theme = EditorView.theme({
  "&": {
    height: "100%",
    fontSize: "13px",
    backgroundColor: "var(--surface)",
    color: "var(--text)",
  },
  ".cm-scroller": {
    fontFamily: "var(--mono)",
    lineHeight: "1.6",
  },
  ".cm-content": { caretColor: "var(--ink)", padding: "10px 0" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--ink)", borderLeftWidth: "2px" },
  "&.cm-focused": { outline: "none" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": {
    backgroundColor: "color-mix(in srgb, var(--ink) 26%, transparent) !important",
  },
  ".cm-gutters": {
    backgroundColor: "var(--surface)",
    color: "var(--text-3)",
    border: "none",
    paddingLeft: "6px",
  },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--text)" },
  ".cm-activeLine": { backgroundColor: "var(--hover)" },
  ".cm-matchingBracket, &.cm-focused .cm-matchingBracket": {
    backgroundColor: "color-mix(in srgb, var(--ink) 20%, transparent)",
    outline: "1px solid color-mix(in srgb, var(--ink) 50%, transparent)",
  },
  ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, #f2b33d 35%, transparent)" },
  ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, #f2b33d 65%, transparent)" },
  ".cm-panels": { backgroundColor: "var(--surface-2)", color: "var(--text)", borderColor: "var(--line)" },
  ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--line)" },
  ".cm-panel.cm-search": { padding: "8px 10px", fontFamily: "var(--font)" },
  ".cm-panel.cm-search input, .cm-panel.cm-search button": { fontFamily: "var(--font)", fontSize: "12px" },
  ".cm-textfield": {
    backgroundColor: "var(--surface)",
    border: "1px solid var(--line-strong)",
    borderRadius: "5px",
    padding: "3px 6px",
    color: "var(--text)",
  },
  ".cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--surface)",
    border: "1px solid var(--line-strong)",
    borderRadius: "5px",
    color: "var(--text)",
  },
  ".cm-tooltip": {
    backgroundColor: "var(--raised)",
    border: "1px solid var(--line)",
    borderRadius: "8px",
    boxShadow: "var(--shadow-pop)",
  },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--sel)", color: "var(--text)" },
  ".cm-foldPlaceholder": { backgroundColor: "var(--hover)", border: "none", color: "var(--text-2)" },
});

// Colours follow Quill's palette; CSS variables make them work in both themes.
const highlight = HighlightStyle.define([
  { tag: [t.keyword, t.operatorKeyword, t.modifier, t.controlKeyword], color: "var(--hl-keyword)", fontWeight: "600" },
  { tag: [t.string, t.special(t.string), t.regexp, t.attributeValue], color: "var(--hl-string)" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--hl-number)" },
  { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], color: "var(--text-3)", fontStyle: "italic" },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.definition(t.function(t.variableName))], color: "var(--hl-func)" },
  { tag: [t.typeName, t.className, t.namespace, t.tagName], color: "var(--hl-type)" },
  { tag: [t.propertyName, t.attributeName], color: "var(--hl-prop)" },
  { tag: [t.heading], color: "var(--hl-keyword)", fontWeight: "700" },
  { tag: [t.emphasis], fontStyle: "italic" },
  { tag: [t.strong], fontWeight: "700" },
  { tag: [t.link, t.url], color: "var(--hl-func)", textDecoration: "underline" },
  { tag: [t.meta, t.processingInstruction], color: "var(--hl-type)" },
  { tag: [t.invalid], color: "var(--danger)" },
]);

export type EditorHandle = {
  getText: () => string;
  focus: () => void;
  markSaved: () => void;
  destroy: () => void;
};

export async function createEditor(
  parent: HTMLElement,
  opts: {
    text: string;
    fileName: string;
    readOnly: boolean;
    onDirty: (dirty: boolean) => void;
    onSave: () => void;
  },
): Promise<EditorHandle> {
  const lang = new Compartment();
  let saved = opts.text;
  let dirty = false;

  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: opts.text,
      extensions: [
        basicSetup,
        keymap.of([
          indentWithTab,
          {
            key: "Mod-s",
            preventDefault: true,
            run: () => {
              opts.onSave();
              return true;
            },
          },
        ]),
        theme,
        syntaxHighlighting(highlight),
        lang.of([]),
        EditorState.readOnly.of(opts.readOnly),
        EditorView.editable.of(!opts.readOnly),
        EditorView.lineWrapping,
        EditorView.updateListener.of((u) => {
          if (!u.docChanged) return;
          const now = u.state.doc.length !== saved.length || u.state.doc.toString() !== saved;
          if (now !== dirty) {
            dirty = now;
            opts.onDirty(dirty);
          }
        }),
      ],
    }),
  });

  // Language support for this file type loads in the background.
  const desc = LanguageDescription.matchFilename(languages, opts.fileName);
  if (desc) {
    desc
      .load()
      .then((support) => view.dispatch({ effects: lang.reconfigure(support) }))
      .catch(() => {});
  }

  return {
    getText: () => view.state.doc.toString(),
    focus: () => view.focus(),
    markSaved: () => {
      saved = view.state.doc.toString();
      dirty = false;
      opts.onDirty(false);
    },
    destroy: () => view.destroy(),
  };
}
