import type { PageFrame } from "./types"
import { resolveHref, SiteFooter, SiteNav } from "./site"
import { marketSlug, topic, type Mod } from "./marketplace"

function ModRow({ mod }: { mod: Mod }) {
  const id = mod.author + "/" + mod.name
  const url = "https://github.com/" + id
  return (
    <li>
      <a class="mod-cover" href={url} aria-label={"Open " + id + " on GitHub"}>
        {mod.cover ? (
          <img
            src={`https://raw.githubusercontent.com/${id}/${mod.sha}/${mod.cover}`}
            alt=""
            loading="lazy"
          />
        ) : (
          <span aria-hidden="true">{mod.name.slice(0, 2).toUpperCase()}</span>
        )}
      </a>
      <div class="mod-info">
        <a href={"https://github.com/" + mod.author}>{mod.author}</a>
        <h2>
          <a href={url}>{mod.name}</a>
        </h2>
        <p>{mod.description || "No description provided."}</p>
      </div>
      <div class="mod-version">
        <time dateTime={mod.updated}>
          Updated{" "}
          {new Date(mod.updated).toLocaleDateString("en-US", {
            month: "short",
            day: "numeric",
            year: "numeric",
            timeZone: "UTC",
          })}
        </time>
        {mod.sha ? (
          <a href={url + "/commit/" + mod.sha} title={mod.sha}>
            Latest commit <code>{mod.sha.slice(0, 8)}</code>
          </a>
        ) : (
          "No commits"
        )}
      </div>
    </li>
  )
}

export const MarketplaceFrame: PageFrame = {
  name: "marketplace",
  render({ componentData, footer }) {
    const { slug, marketplace } = componentData.fileData
    const { mods, total, page, pages, status } = marketplace ?? {
      mods: [],
      total: 0,
      page: 1,
      pages: 1,
      status: "unavailable",
    }
    const href = (n: number) => resolveHref(marketSlug(n), slug!)
    return (
      <div class="marketplace">
        <SiteNav {...componentData} />
        <main>
          <header>
            <div>
              <h1>Marketplace</h1>
              <p>
                Community mods for Jeg. Review the source and requested permissions before
                installing.
              </p>
            </div>
            <a class="btn is-primary" href={resolveHref("ui-mods#sharing-layouts-and-mods", slug!)}>
              Share a mod
            </a>
          </header>
          <div class="market-summary">
            <strong>
              {status === "unavailable"
                ? "Listing unavailable"
                : total + " community " + (total === 1 ? "mod" : "mods")}
            </strong>
            <a href={"https://github.com/topics/" + topic}>#{topic}</a>
          </div>
          {status === "cached" && (
            <p>GitHub was unavailable during the last build. Showing the previous listing.</p>
          )}
          {mods.length ? (
            <ul class="market-list">
              {mods.map((mod) => (
                <ModRow mod={mod} />
              ))}
            </ul>
          ) : (
            <p>
              {status === "unavailable"
                ? "Check the GitHub topic for the latest mods."
                : "No mods yet. Add the topic to your public GitHub repository to list it here."}
            </p>
          )}
          {pages > 1 && (
            <nav aria-label="Marketplace pages">
              {page > 1 && (
                <a rel="prev" href={href(page - 1)}>
                  ← Previous
                </a>
              )}
              <span>
                Page {page} of {pages}
              </span>
              {page < pages && (
                <a rel="next" href={href(page + 1)}>
                  Next →
                </a>
              )}
            </nav>
          )}
        </main>
        <SiteFooter props={componentData} footer={footer} />
      </div>
    )
  },
}
