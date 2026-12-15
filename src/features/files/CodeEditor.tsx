import { useEffect, useRef } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { basicSetup } from "codemirror";
import { indentWithTab } from "@codemirror/commands";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { markdown } from "@codemirror/lang-markdown";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { tags as t } from "@lezer/highlight";
import { styleNonce } from "../../lib/csp";

/** Colours from the app's tokens, so the editor follows the light and dark themes. */
const theme = EditorView.theme({
  "&": { height: "100%", fontSize: "13px", backgroundColor: "var(--c-canvas)", color: "var(--c-fg)" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55" },
  ".cm-gutters": { backgroundColor: "var(--c-surface)", color: "var(--c-subtle)", borderRight: "1px solid var(--c-line)" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "color-mix(in srgb, var(--c-hover) 60%, transparent)" },
  ".cm-cursor": { borderLeftColor: "var(--c-accent)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": { backgroundColor: "var(--c-accent-soft) !important" },
  ".cm-panels": { backgroundColor: "var(--c-surface)", color: "var(--c-fg)" },
  ".cm-searchMatch": { backgroundColor: "var(--c-warning-soft)" },
});

const highlight = HighlightStyle.define([
  { tag: [t.heading1, t.heading2, t.heading3], color: "var(--c-accent)", fontWeight: "600" },
  { tag: t.heading, color: "var(--c-accent)" },
  { tag: [t.keyword, t.controlKeyword, t.definitionKeyword], color: "var(--c-info)" },
  { tag: [t.string, t.special(t.string)], color: "var(--c-success)" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--c-warning)" },
  { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--c-subtle)", fontStyle: "italic" },
  { tag: [t.propertyName, t.attributeName], color: "var(--c-fg)" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "var(--c-accent)" },
  { tag: [t.link, t.url], color: "var(--c-info)", textDecoration: "underline" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "600" },
]);

function languageFor(lang: string) {
  if (lang === "markdown") return [markdown()];
  if (lang === "javascript") return [javascript()];
  if (lang === "json") return [json()];
  return [];
}

/**
 * CodeMirror 6, loaded only on the Files page. `value` is applied when the document changes from
 * outside (file switch, reload); typing reports through `onChange`. Ctrl/Cmd+S calls `onSave`.
 */
export default function CodeEditor({
  value,
  language,
  onChange,
  onSave,
  label,
}: {
  value: string;
  language: string;
  onChange: (text: string) => void;
  onSave: () => void;
  label: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const handlers = useRef({ onChange, onSave });
  useEffect(() => {
    handlers.current = { onChange, onSave };
  });

  useEffect(() => {
    if (!host.current) return;
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          keymap.of([indentWithTab, { key: "Mod-s", preventDefault: true, run: () => (handlers.current.onSave(), true) }]),
          ...languageFor(language),
          theme,
          syntaxHighlighting(highlight),
          // The style sheet CodeMirror injects must carry the policy nonce (no unsafe-inline).
          EditorView.cspNonce.of(styleNonce()),
          EditorView.lineWrapping,
          EditorView.contentAttributes.of({ "aria-label": label }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) handlers.current.onChange(u.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = v;
    return () => {
      v.destroy();
      view.current = null;
    };
    // A new editor per file and language; `value` updates are applied below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [language, label]);

  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    }
  }, [value]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" />;
}
