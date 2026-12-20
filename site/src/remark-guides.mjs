const REPO = "https://github.com/ciokyyy/wick-loop/blob/main/docs/";

// Starlight renders the title itself, and guide links are written for GitHub, so drop the H1 and map links to site routes.
export default function remarkGuides() {
  return (tree) => {
    if (tree.children[0]?.type === "heading" && tree.children[0].depth === 1) tree.children.shift();
    const walk = (node) => {
      if (node.type === "link" && !/^[a-z]+:|^#/.test(node.url)) {
        const [path, hash] = node.url.split("#");
        if (path.startsWith("../")) node.url = REPO + path.slice(3) + (hash ? `#${hash}` : "");
        else if (path.endsWith(".md")) node.url = `/docs/${path === "README.md" ? "" : path.slice(0, -3) + "/"}${hash ? `#${hash}` : ""}`;
      }
      node.children?.forEach(walk);
    };
    walk(tree);
  };
}
