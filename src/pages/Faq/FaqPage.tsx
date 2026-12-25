import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryParam } from "@/app/router/router";
import { ReportProblem } from "@/components/ReportProblem/ReportProblem";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import de from "@/faq/de.md?raw";
import en from "@/faq/en.md?raw";
import tr from "@/faq/tr.md?raw";
import { faqForPlatform } from "@/faq/platformText";
import { currentPlatform } from "@/lib/platform";
import { parse, renderBlock } from "@/guide/markdown";
import "@/pages/Guide/GuidePage.css";

/**
 * FAQ text per language; languages without one read the English text.
 * German has no screenshots of its own yet and shows the English ones.
 */
const CONTENT: Record<string, string> = { tr, de, en };

/** Screenshots per language: src/faq/shots/<lang>/<name>.webp. */
const SHOT_FILES = import.meta.glob("@/faq/shots/*/*.webp", { eager: true, query: "?url", import: "default" }) as Record<
  string,
  string
>;
const SHOTS: Record<string, Record<string, string>> = {};
for (const [path, url] of Object.entries(SHOT_FILES)) {
  const m = /shots\/([^/]+)\/([^/]+)\.webp$/.exec(path);
  if (m) (SHOTS[m[1]] ??= {})[m[2]] = url;
}

/**
 * #/faq: questions and answers per sidebar menu, with screenshots of each
 * screen (sample data, labelled as such). `?s=<slug>` opens one section.
 */
export function FaqPage() {
  const { t, i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage ?? "en").split("-")[0];
  const textLang = lang in CONTENT ? lang : "en";
  const blocks = useMemo(() => parse(faqForPlatform(CONTENT[textLang], textLang, currentPlatform())), [textLang]);
  const images = SHOTS[textLang] ?? SHOTS.en ?? {};
  const sections = blocks.flatMap((b) => (b.kind === "h2" ? [{ slug: b.slug, text: b.text }] : []));
  const [section, setSection] = useQueryParam("s");
  const [zoom, setZoom] = useState<{ src: string; alt: string } | null>(null);

  useEffect(() => {
    if (!section) return;
    document.getElementById(section)?.scrollIntoView({ block: "start" });
  }, [section, blocks]);

  const toc = (
    <nav aria-label={t("guide.contents")} className="ae-guide__toc">
      <p className="ae-guide__toctitle">{t("guide.contents")}</p>
      <ol>
        {sections.map((s) => (
          <li key={s.slug}>
            <a
              href={`#/faq?s=${s.slug}`}
              aria-current={section === s.slug ? "true" : undefined}
              onClick={(e) => {
                e.preventDefault();
                setSection(s.slug);
                document.getElementById(s.slug)?.scrollIntoView({ block: "start" });
              }}
            >
              {s.text}
            </a>
          </li>
        ))}
      </ol>
      {!(lang in CONTENT) ? <p className="ae-subtle">{t("guide.englishOnly")}</p> : null}
    </nav>
  );

  const title = blocks.flatMap((b) => (b.kind === "h1" ? [b.text] : []))[0];
  return (
    <PageShell title={title ?? t("nav.faq")} crumbs={[{ label: t("nav.groups.research") }]} left={toc} actions={<ReportProblem />}>
      <article className="ae-guide ae-guide--wide">
        {blocks.map((b, i) => renderBlock(b, i, images, (src, alt) => setZoom({ src, alt })))}
      </article>
      {zoom ? <ImageViewer {...zoom} onClose={() => setZoom(null)} /> : null}
    </PageShell>
  );
}

/**
 * One screenshot, full window. A native modal dialog: Esc closes it, the page
 * behind it is inert, and closing hands the focus back to the image's button.
 * A click anywhere closes it too.
 */
function ImageViewer({ src, alt, onClose }: { src: string; alt: string; onClose: () => void }) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (el && !el.open) el.showModal();
  }, []);
  return (
    <dialog ref={ref} className="ae-guide__lightbox" aria-label={alt} onClose={onClose} onClick={() => ref.current?.close()}>
      <button type="button" className="ae-guide__lightboxclose" autoFocus>
        {t("report.close")}
      </button>
      <img src={src} alt="" />
      <p>{alt}</p>
    </dialog>
  );
}
