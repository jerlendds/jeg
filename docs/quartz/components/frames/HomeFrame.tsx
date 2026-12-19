import { PageFrame, PageFrameProps } from "./types"
import { FullSlug } from "../../util/path"
import { repoFacts } from "./home/repo"
import { FeatureVisual, HeroWall } from "./home/visuals"
import { Link, Mark, resolveHref, SiteFooter, SiteNav, TwoTone } from "./site"

/**
 * Home frame: a landing page instead of a document. A page opts in with
 * `view: home` in its frontmatter (see renderPage.tsx); the copy comes from the
 * page's `home:` frontmatter. A line break in a title starts its second, muted tone.
 * The Markdown body is not rendered here; it still feeds search, the RSS feed and
 * the page description.
 */

interface HomeData {
  announcement?: { text: string; link?: Link }
  hero?: {
    title: string
    lede: string
    primary?: Link
    secondary?: Link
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
    items: { title: string; body: string; visual?: string; status?: string; link?: Link }[]
  }
  plans?: {
    title: string
    lede?: string
    items: {
      name: string
      price: string
      unit?: string
      body: string
      status?: string
      cta?: Link
    }[]
  }
  questions?: { title: string; items: { q: string; a: string }[] }
  close?: { title: string; command?: string; note?: string; primary?: Link; secondary?: Link }
}

function Action({ link, slug, kind }: { link?: Link; slug: FullSlug; kind: string }) {
  if (!link) return null
  return (
    <a class={kind} href={resolveHref(link.href, slug)}>
      {link.label}
    </a>
  )
}

function SectionHead({ id, title, lede }: { id: string; title: string; lede?: string }) {
  return (
    <div class="home-head">
      <h2 id={id} class="display">
        <TwoTone text={title} />
      </h2>
      {lede && <p>{lede}</p>}
    </div>
  )
}

function anchor(title: string): string {
  return title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
}

/** "zed v1.33.0 + 25 patches", counted from the repository when it is there. */
function Proof() {
  const { tag, patches } = repoFacts()
  if (!tag || patches.length === 0) return null
  const sum = (key: "added" | "removed") => patches.reduce((n, p) => n + p[key], 0)
  return (
    <span>
      zed {tag} + {patches.length} patches · +{sum("added")} −{sum("removed")} lines
    </span>
  )
}

export const HomeFrame: PageFrame = {
  name: "home",
  render({ componentData, footer }: PageFrameProps) {
    const slug = componentData.fileData.slug!
    const fm = (componentData.fileData.frontmatter ?? {}) as Record<string, unknown>
    const data = (fm.home ?? {}) as HomeData
    const { announcement, hero, compare, features, plans, questions, close } = data

    return (
      <div class="home">
        <SiteNav {...componentData} />

        <main>
          {hero && (
            <section class="home-hero" aria-labelledby="home-title">
              <HeroWall />
              <div class="home-hero-text">
                <h1 id="home-title" class="display">
                  <TwoTone text={hero.title} />
                </h1>
                <p class="home-lede">{hero.lede}</p>
                <div class="home-actions">
                  <Action link={hero.primary} slug={slug} kind="btn is-primary" />
                  <Action link={hero.secondary} slug={slug} kind="more-link" />
                </div>
                <p class="home-facts">
                  <Proof />
                  {hero.definition && <span>{hero.definition}</span>}
                </p>
              </div>
              <small class="home-wall-note">Drawn from real files, not screenshots</small>
            </section>
          )}

          {announcement && (
            <p class="home-announce">
              {announcement.text} <Action link={announcement.link} slug={slug} kind="more-link" />
            </p>
          )}

          {compare && (
            <section aria-labelledby="home-compare">
              <SectionHead id="home-compare" title={compare.title} lede={compare.lede} />
              <table class="home-compare">
                <thead>
                  <tr>
                    <th scope="col">{compare.with.title}</th>
                    <th scope="col">{compare.without.title}</th>
                  </tr>
                </thead>
                <tbody>
                  {compare.with.items.map((item, i) => (
                    <tr>
                      <td>{item}</td>
                      <td>{compare.without.items[i]}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}

          {features && (
            <section aria-labelledby="home-features">
              <SectionHead id="home-features" title={features.title} lede={features.lede} />
              <div class="home-features">
                <nav aria-label="Features">
                  <ul>
                    {features.items.map((item) => (
                      <li>
                        <a href={`#${anchor(item.title)}`}>{item.title}</a>
                      </li>
                    ))}
                  </ul>
                </nav>
                <div>
                  {features.items.map((item) => (
                    <article class="home-feature">
                      <h3 id={anchor(item.title)}>
                        {item.title}
                        {item.status && <span class="badge">{item.status}</span>}
                      </h3>
                      <p>{item.body}</p>
                      {item.visual && <FeatureVisual name={item.visual} />}
                      <Action link={item.link} slug={slug} kind="more-link" />
                    </article>
                  ))}
                </div>
              </div>
            </section>
          )}

          {plans && (
            <section aria-labelledby="home-plans">
              <SectionHead id="home-plans" title={plans.title} lede={plans.lede} />
              <div class="home-plans">
                {plans.items.map((plan) => (
                  <div class="home-plan">
                    <h3>
                      {plan.name}
                      {plan.status && <span class="badge">{plan.status}</span>}
                    </h3>
                    <p class="home-price">
                      {plan.price}
                      {plan.unit && <span> {plan.unit}</span>}
                    </p>
                    <p>{plan.body}</p>
                    <Action link={plan.cta} slug={slug} kind="more-link" />
                  </div>
                ))}
              </div>
            </section>
          )}

          {questions && (
            <section class="home-questions" aria-labelledby="home-questions">
              <h2 id="home-questions" class="display">
                <TwoTone text={questions.title} />
              </h2>
              <div>
                {questions.items.map(({ q, a }) => (
                  <details>
                    <summary>{q}</summary>
                    <p>{a}</p>
                  </details>
                ))}
              </div>
            </section>
          )}

          {close && (
            <section class="home-close" aria-labelledby="home-close">
              <Mark class="ghost-mark" />
              <h2 id="home-close" class="display">
                <TwoTone text={close.title} />
              </h2>
              {close.command && (
                <pre class="home-command">
                  <code>{close.command}</code>
                </pre>
              )}
              {close.note && <p>{close.note}</p>}
              <div class="home-actions">
                <Action link={close.primary} slug={slug} kind="btn is-primary" />
                <Action link={close.secondary} slug={slug} kind="more-link" />
              </div>
            </section>
          )}
        </main>

        <SiteFooter props={componentData} footer={footer} />
      </div>
    )
  },
}
