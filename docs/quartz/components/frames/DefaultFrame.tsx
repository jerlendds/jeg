import { PageFrame, PageFrameProps } from "./types"
import HeaderConstructor from "../Header"
import { Mark, SiteFooter, SiteNav } from "./site"

const Header = HeaderConstructor()

/**
 * The default page frame — three-column layout with left sidebar, center
 * content (header + body + afterBody), and right sidebar, followed by a footer.
 *
 * The original Quartz layout, with Jeg's site header and footer around it. A page's
 * `tagline` frontmatter becomes the muted second line of its title, and its `description`
 * the paragraph under it.
 */
export const DefaultFrame: PageFrame = {
  name: "default",
  render({
    componentData,
    header,
    beforeBody,
    pageBody: Content,
    afterBody,
    left,
    right,
    footer,
    sidebars,
  }: PageFrameProps) {
    const { tagline, description } = (componentData.fileData.frontmatter ?? {}) as {
      tagline?: string
      description?: string
    }
    return (
      <>
        <SiteNav {...componentData} />
        <aside class="left sidebar" data-sidebar-mode={sidebars?.left ?? "fit"}>
          {left.map((BodyComponent) => (
            <BodyComponent {...componentData} />
          ))}
        </aside>
        <main class="center">
          <div class="page-header">
            <Mark class="ghost-mark" />
            <Header {...componentData}>
              {header.map((HeaderComponent) => (
                <HeaderComponent {...componentData} />
              ))}
            </Header>
            <div class="popover-hint">
              {beforeBody.map((BodyComponent) => (
                <BodyComponent {...componentData} />
              ))}
              {tagline && <p class="page-tagline">{tagline}</p>}
              {description && <p class="page-lede">{description}</p>}
            </div>
          </div>
          <Content {...componentData} />
          <hr />
          <div class="page-footer">
            {afterBody.map((BodyComponent) => (
              <BodyComponent {...componentData} />
            ))}
          </div>
        </main>
        <aside class="right sidebar" data-sidebar-mode={sidebars?.right ?? "fit"}>
          {right.map((BodyComponent) => (
            <BodyComponent {...componentData} />
          ))}
        </aside>
        <SiteFooter props={componentData} footer={footer} />
      </>
    )
  },
}
