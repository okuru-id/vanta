import { childrenOf, layout, type Layer, type StudioImage } from "./studio";
import { backgroundStyle, isShape, shapeStroke, layerStyle, validImageSource } from "./studioStyle";

export type StudioFormat = "vue" | "html";
export type ImageFormat = "png" | "svg";
type FontFamily = (item: Layer) => string | undefined;
type ImageSource = (image: StudioImage) => string | undefined;

// Only explicit local exports embed original files. Code returned to an agent
// uses relative references, so a crop never discloses the full source file.
function imageUrl(image: StudioImage, source?: ImageSource) {
  if (source) {
    const url = source(image);
    if (!url || !validImageSource(url)) throw new Error("Invalid or missing Studio image.");
    return url;
  }
  const extension = image.format === "lucide" ? "svg" : image.format;
  if (!/^[a-z0-9-]+$/i.test(image.assetId) || !/^(png|jpeg|svg|webp)$/.test(extension)) throw new Error("Invalid Studio image.");
  return `./assets/${image.assetId}.${extension}`;
}

function escape(value: string, single = false) {
  const encoded = value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return single ? encoded.replace(/'/g, "&#39;") : encoded.replace(/"/g, "&quot;");
}

export function fileName(name: string, format: StudioFormat | ImageFormat | "json") {
  const base = name.match(/[a-z0-9]+/gi)?.map(word => word[0].toUpperCase() + word.slice(1)).join("").slice(0, 64);
  return `${base?.startsWith("Studio") ? base : "Studio" + (base || "Design")}.${format}`;
}

function component(item: Layer, inButton: boolean) {
  if (item.kind !== "frame" && item.kind !== "group") return;
  if (!inButton && /^(button|tombol)\b/i.test(item.name)) return "Button";
  if (/^badge\b/i.test(item.name)) return "Badge";
}

// Share the canvas paints and typography. Keep local transforms nested so the
// browser does the same parent rotation as the flat editor scene.
function attributes(item: Layer, parent: Layer | undefined, vue: boolean, widget: boolean, family?: string, source?: ImageSource) {
  const url = !isShape(item.kind) && item.image ? imageUrl(item.image, source) : undefined;
  const style = layerStyle(item, family, url);
  const classes: string[] = [];
  const flow = item.autoLayout;
  const managed = parent?.autoLayout;
  const absolute = !!parent && !managed;
  if (!absolute) { delete style.left; delete style.top; }
  if (!item.rotation) delete style.transform;
  if (!item.radius && item.kind !== "ellipse" && !widget) delete style.borderRadius;
  const position = absolute ? "absolute" : "relative";
  if (vue) classes.push(position, "box-border", flow ? "flex" : "block");
  else Object.assign(style, { position, boxSizing: "border-box", display: flow ? "flex" : "block" });

  if (item.kind === "text") {
    if (vue) classes.push("overflow-hidden", "whitespace-pre-wrap", "wrap-break-word");
    else Object.assign(style, { overflow: "hidden", whiteSpace: "pre-wrap", overflowWrap: "break-word" });
  }
  if (widget) {
    // shadcn defaults include spacing and a border that would move the children.
    classes.push("border-0", "p-0", "overflow-visible");
  }
  if (managed) {
    const main = managed.direction === "x" ? "width" : "height";
    const cross = managed.direction === "x" ? "height" : "width";
    const fill = item[`${main}Mode`] === "fill";
    style.flex = fill ? "1 0 1px" : "none";
    if (fill) {
      style[main] = "1px";
      if (main === "width") style.minWidth = "1px";
      else style.minHeight = "1px";
    }
    if (item[`${cross}Mode`] === "fill") style[cross] = "100%";
  }
  if (item.widthMode === "hug") style.width = "max-content";
  if (item.heightMode === "hug") style.height = "max-content";
  if (flow) {
    style.gap = flow.gap + "px";
    style.padding = `${flow.paddingY}px ${flow.paddingX}px`;
    if (vue) {
      classes.push(flow.direction === "x" ? "flex-row" : "flex-col",
        "items-" + flow.align, "content-" + flow.align,
        "justify-" + (flow.justify === "space-between" ? "between" : flow.justify));
      if (flow.wrap) classes.push("flex-wrap");
    } else {
      style.flexDirection = flow.direction === "x" ? "row" : "column";
      style.alignItems = style.alignContent = flow.align;
      style.justifyContent = flow.justify;
      if (flow.wrap) style.flexWrap = "wrap";
    }
  }
  const css = serializeStyle(style, url, item);
  return (vue ? `class="${escape(classes.join(" "))}" ` : "") + `style="${escape(css)}"`;
}

function serializeStyle(style: ReturnType<typeof layerStyle>, url: string | undefined, item: Layer) {
  return Object.entries(style).filter(([, value]) => value != null).map(([key, value]) => {
    // Exempt only the URL we generated above. Check the remaining paint too.
    const prefix = url && key === (item.image?.format === "lucide" ? "mask" : "background") ? `url("${url}")` : "";
    const rest = String(value).slice(prefix.length);
    if (!String(value).startsWith(prefix) || /[;{}<>\\]|url\s*\(/i.test(rest)) throw new Error("Invalid Studio style.");
    return key.replace(/[A-Z]/g, c => "-" + c.toLowerCase()) + ": " + value;
  }).join("; ");
}

function renderShape(item: Layer, source?: ImageSource) {
  const url = item.image && imageUrl(item.image, source);
  const css = serializeStyle(backgroundStyle(item, url), url, item);
  const stroke = shapeStroke(item);
  const attrs = stroke && Object.entries(stroke).map(([key, value]) => key + '="' + escape(String(value)) + '"').join(" ");
  const svg = attrs ? '<svg style="display: block" width="100%" height="100%" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><polygon ' + attrs + ' /></svg>' : "";
  return '<span style="position: absolute; inset: 0; ' + escape(css) + '">' + svg + '</span>';
}

export function exportStudio(layers: Layer[], id: string, format: StudioFormat, family?: FontFamily, source?: ImageSource) {
  const root = layers.find(item => item.id === id);
  if (!root || !layout(layers).some(item => item.id === id && !item.concealed)) {
    throw new Error("Select one visible layer to export.");
  }
  const children = childrenOf(layers);
  const vue = format === "vue";
  const imports = new Set<string>();
  function render(item: Layer, depth: number, parent?: Layer, inline = false, inButton = false): string {
    const pad = "  ".repeat(depth);
    const widget = vue && component(item, inButton);
    if (widget) imports.add(widget);
    const tag = widget || (inline || item.kind === "text" ? "span" : "div");
    const attrs = attributes(item, parent, vue, !!widget, family?.(item), source);
    const type = widget === "Button" ? ' type="button" variant="ghost"' : "";
    const start = `${pad}<${tag}${type} data-layer="${escape(item.name)}"\n${pad}  ${attrs}`;
    if (item.kind === "text") {
      // A static Vue text node would collapse whitespace and evaluate {{ ... }}.
      const literal = escape(JSON.stringify(item.text), true);
      return vue ? `${start}\n${pad}  v-text='${literal}' />` : `${start}>${escape(item.text)}</span>`;
    }
    const body = isShape(item.kind) ? renderShape(item, source) : children.get(item.id)?.filter(child => !child.hidden)
      .map(child => render(child, depth + 1, item, inline || !!widget, inButton || widget === "Button")).join("\n");
    return start + ">" + (body ? "\n" + body + "\n" + pad : "") + `</${tag}>`;
  }
  const body = render(root, 1);
  const script = imports.size ? '<script setup lang="ts">\n' +
    [...imports].map(name => `import { ${name} } from "@/components/ui/${name.toLowerCase()}";`).join("\n") + "\n</script>\n\n" : "";
  const code = vue ? `${script}<template>\n${body}\n</template>\n` :
    `<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escape(root.name)}</title>
  <style>body { margin: 0; font-family: system-ui, sans-serif; }</style>
</head>
<body>
${body}
</body>
</html>
`;
  return { filename: fileName(root.name, format), code };
}
