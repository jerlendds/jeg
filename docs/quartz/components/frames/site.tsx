import { JSX } from "preact"
import { FullSlug, joinSegments, pathToRoot } from "../../util/path"
import { QuartzComponentProps } from "../types"

/** Site-wide chrome shared by the default and home frames: mark, header, footer. */

const REPO = "https://github.com/jerlendds/jeg"
const RELEASES = `${REPO}/releases`

export interface Link {
  label: string
  href: string
}

export function resolveHref(href: string, slug: FullSlug): string {
  if (/^(https?:|mailto:|#)/.test(href)) return href
  return joinSegments(pathToRoot(slug), href)
}

/** Jeg's mark: four square pixels. */
export function Mark({ class: cls = "jeg-mark" }: { class?: string }) {
  return (
    <svg class={cls} viewBox="0 0 10 10" aria-hidden="true">
      <path d="M0 0h4v4H0zM6 0h4v4H6zM0 6h4v4H0zM6 6h4v4H6z" />
    </svg>
  )
}

/** A heading in two tones: the first line in ink, anything after a line break in muted. */
export function TwoTone({ text }: { text: string }) {
  const [first, ...rest] = text.trim().split("\n")
  return (
    <>
      {first}
      {rest.length > 0 && <span class="tone-2"> {rest.join(" ")}</span>}
    </>
  )
}

/** Blog joins the navigation once it has a post besides its index. */
function hasPosts(allFiles: QuartzComponentProps["allFiles"]): boolean {
  return allFiles.some((f) => f.slug?.startsWith("blog/") && f.slug !== "blog/index")
}

export function SiteNav({ fileData, allFiles }: QuartzComponentProps) {
  const slug = fileData.slug!
  const links: (Link & { active?: boolean })[] = [
    { label: "Docs", href: "mods/", active: slug.startsWith("mods/") },
    {
      label: "Marketplace",
      href: "marketplace",
      active: slug === "marketplace" || slug.startsWith("marketplace-page-"),
    },
    { label: "Roadmap", href: "roadmap/", active: slug.startsWith("roadmap/") },
    ...(hasPosts(allFiles)
      ? [{ label: "Blog", href: "blog/", active: slug.startsWith("blog/") }]
      : []),
    { label: "Releases", href: RELEASES },
  ]
  return (
    <div class="site-nav" role="banner">
      <a class="site-wordmark" href={resolveHref(".", slug)} aria-label="Jeg home">
        <Mark />
        Jeg
      </a>
      <nav aria-label="Main">
        <ul>
          {links.map((link) => (
            <li>
              <a
                href={resolveHref(link.href, slug)}
                {...(link.active ? { "aria-current": "page" } : {})}
              >
                {link.label}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <div class="site-nav-end">
        <a href={REPO}>GitHub</a>
        <a class="btn is-primary is-small" href={RELEASES}>
          Download
        </a>
      </div>
    </div>
  )
}

const COLUMNS: { title: string; links: Link[] }[] = [
  {
    title: "Product",
    links: [
      { label: "Download", href: RELEASES },
      { label: "Roadmap", href: "roadmap/" },
      { label: "Milestones", href: "roadmap/milestones" },
    ],
  },
  {
    title: "Learn",
    links: [
      { label: "Native UI mods", href: "mods/" },
      { label: "Marketplace", href: "marketplace" },
      { label: "Install a mod", href: "mods/getting-started#install-a-local-mod" },
      { label: "Workspace layouts", href: "mods/layouts" },
    ],
  },
  {
    title: "Project",
    links: [
      { label: "GitHub", href: REPO },
      { label: "Issues", href: `${REPO}/issues` },
    ],
  },
]

export function SiteFooter({
  props,
  footer,
}: {
  props: QuartzComponentProps
  footer: ((p: QuartzComponentProps) => unknown)[]
}) {
  const slug = props.fileData.slug!
  return (
    <div class="site-footer">
      <div class="site-footer-brand">
        <Mark />
        <p>
          <strong>Jeg</strong>
          <br />
          Zed, pinned and patched.
        </p>
        {footer.map((Footer) => {
          const Component = Footer as (p: QuartzComponentProps) => JSX.Element
          return <Component {...props} />
        })}
      </div>
      {COLUMNS.map((col) => (
        <nav aria-label={col.title}>
          <h2>{col.title}</h2>
          <ul>
            {col.links.map((link) => (
              <li>
                <a href={resolveHref(link.href, slug)}>{link.label}</a>
              </li>
            ))}
          </ul>
        </nav>
      ))}
    </div>
  )
}
