import { PageFrame, PageFrameProps } from "./types"
import { FullSlug, joinSegments, pathToRoot } from "../../util/path"
import { FeatureVisual, PixelGlyph } from "./home/visuals"

/**
 * Home frame: a landing page instead of a document. A page opts in with
 * `view: home` in its frontmatter (see renderPage.tsx); the copy comes from the
 * page's `home:` frontmatter. The Markdown body is not rendered here; it still
 * feeds search, the RSS feed and the page description.
 */

interface Link {
  label: string
  href: string
}

interface HomeData {
  announcement?: { text: string; link?: Link }
  nav?: Link[]
  hero?: {
    title: string
    lede: string
    primary?: Link
    secondary?: Link
    proof?: string
    definition?: string
  }
  compare?: {
    title: string
    lede?: string
    with: { title: string; items: string[] }
    without: { title: string; items: string[] }
  }
  features?: {
    title: string
    lede?: string
    items: { title: string; body: string; visual: string }[]
  }
  plans?: {
    title: string
    items: {
      name: string
      price: string
      unit?: string
      body: string
      status?: string
      cta?: Link
    }[]
  }
  close?: { title: string; command?: string; primary?: Link; secondary?: Link }
}

function resolveHref(href: string, slug: FullSlug): string {
  if (/^(https?:|mailto:|#)/.test(href)) return href
  return joinSegments(pathToRoot(slug), href)
}

function Action({
  link,
  slug,
  kind,
}: {
  link?: Link
  slug: FullSlug
  kind: "primary" | "secondary"
}) {
  if (!link) return null
  const external = /^https?:/.test(link.href)
  return (
    <a
      class={`home-btn is-${kind}`}
      href={resolveHref(link.href, slug)}
      {...(external ? { rel: "noopener" } : {})}
    >
      {link.label}
    </a>
  )
}

/**
 * Doto draws "." as a five-dot cross, which reads as "+". Display titles get a single
 * square full stop instead; screen readers still hear the period.
 */
function DisplayText({ text }: { text: string }) {
  const parts = text.split(".")
  return (
    <>
      {parts.map((part, i) => {
        if (i === parts.length - 1) return part
        // keep the stop on the same line as the word it ends
        const cut = part.lastIndexOf(" ") + 1
        return (
          <>
            {part.slice(0, cut)}
            <span class="home-nobr">
              {part.slice(cut)}
              <span class="home-stop" aria-hidden="true" />
              <span class="home-sr">.</span>
            </span>
          </>
        )
      })}
    </>
  )
}

export const HomeFrame: PageFrame = {
  name: "home",
  render({ componentData, footer }: PageFrameProps) {
    const slug = componentData.fileData.slug!
    const fm = (componentData.fileData.frontmatter ?? {}) as Record<string, unknown>
    const data = (fm.home ?? {}) as HomeData
    const { announcement, nav = [], hero, compare, features, plans, close } = data

    return (
      <div class="home">
        {announcement && (
          <p class="home-announce">
            {announcement.text}
            {announcement.link && (
              <a href={resolveHref(announcement.link.href, slug)}>{announcement.link.label}</a>
            )}
          </p>
        )}

        <section class="home-hero" aria-labelledby="home-title">
          <div class="home-field" aria-hidden="true" />
          <nav class="home-nav" aria-label="Main">
            <a class="home-mark" href={resolveHref(".", slug)} aria-label="Jeg home">
              <PixelGlyph n={4} />
              jeg
            </a>
            <ul>
              {nav.map((link) => (
                <li>
                  <a href={resolveHref(link.href, slug)}>{link.label}</a>
                </li>
              ))}
            </ul>
          </nav>

          {hero && (
            <div class="home-card">
              <h1 id="home-title" class="home-display">
                <DisplayText text={hero.title} />
              </h1>
              <p class="home-lede">{hero.lede}</p>
              <div class="home-actions">
                <Action link={hero.primary} slug={slug} kind="primary" />
                <Action link={hero.secondary} slug={slug} kind="secondary" />
              </div>
              <div class="home-card-foot">
                {hero.proof && <span class="home-proof">{hero.proof}</span>}
                {hero.definition && <span class="home-definition">{hero.definition}</span>}
              </div>
            </div>
          )}
        </section>

        {compare && (
          <section class="home-compare" aria-labelledby="home-compare-title">
            <div class="home-section-head">
              <h2 id="home-compare-title" class="home-display">
                <DisplayText text={compare.title} />
              </h2>
              {compare.lede && <p>{compare.lede}</p>}
            </div>
            <div class="home-compare-grid">
              {[compare.with, compare.without].map((col, i) => (
                <div class={`home-compare-card${i === 0 ? " is-jeg" : ""}`}>
                  <h3>{col.title}</h3>
                  <ul>
                    {col.items.map((item, n) => (
                      <li>
                        <PixelGlyph n={n + 1} />
                        {item}
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>
          </section>
        )}

        {features && (
          <section class="home-features" aria-labelledby="home-features-title">
            <div class="home-section-head">
              <h2 id="home-features-title" class="home-display">
                <DisplayText text={features.title} />
              </h2>
              {features.lede && <p>{features.lede}</p>}
            </div>
            <div class="home-feature-grid">
              {features.items.map((item) => (
                <article class="home-feature">
                  <FeatureVisual name={item.visual} />
                  <h3>{item.title}</h3>
                  <p>{item.body}</p>
                </article>
              ))}
            </div>
          </section>
        )}

        {plans && (
          <section class="home-plans" aria-labelledby="home-plans-title">
            <div class="home-section-head">
              <h2 id="home-plans-title" class="home-display">
                <DisplayText text={plans.title} />
              </h2>
            </div>
            <div class="home-plan-grid">
              {plans.items.map((plan) => (
                <div class="home-plan">
                  <div class="home-plan-head">
                    <h3>{plan.name}</h3>
                    {plan.status && <span class="home-plan-status">{plan.status}</span>}
                  </div>
                  <p class="home-plan-price">
                    <span class="home-display">{plan.price}</span>
                    {plan.unit && <span class="home-plan-unit">{plan.unit}</span>}
                  </p>
                  <p>{plan.body}</p>
                  <Action link={plan.cta} slug={slug} kind="secondary" />
                </div>
              ))}
            </div>
          </section>
        )}

        {close && (
          <section class="home-close" aria-labelledby="home-close-title">
            <div class="home-field" aria-hidden="true" />
            <div class="home-close-card">
              <h2 id="home-close-title" class="home-display">
                <DisplayText text={close.title} />
              </h2>
              {close.command && (
                <code class="home-command">
                  <span aria-hidden="true">$ </span>
                  {close.command}
                </code>
              )}
              <div class="home-actions">
                <Action link={close.primary} slug={slug} kind="primary" />
                <Action link={close.secondary} slug={slug} kind="secondary" />
              </div>
            </div>
          </section>
        )}

        <div class="home-footer">
          {footer.map((FooterComponent) => (
            <FooterComponent {...componentData} />
          ))}
        </div>
      </div>
    )
  },
}
