import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { basename, join, relative } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const displayedAttributes = new Set([
  "alt", "aria-description", "aria-label", "aria-valuetext", "caption", "description",
  "empty", "heading", "hint", "label", "loading", "notice", "placeholder", "regionLabel", "title",
]);
const brandNames = new Set(["Sroster", "Silkroad Online", "Discord", "Telegram", "phBot", "ZITADEL"]);
const literalExamples: Record<string, readonly string[]> = {
  "gold-history.tsx": ["HH:MM"],
  "quiet-hours.tsx": ["Europe/Istanbul"],
  "route-library.tsx": ["walk,6434,1096,-32 wait,1000 walk,168,97,988,1195,-32"],
  "schedules.tsx": ["HH:MM"],
};

function displayedAttribute(attribute: ts.JsxAttribute): boolean {
  const name = attribute.name.getText();
  const tag = attribute.parent.parent.tagName.getText();
  return displayedAttributes.has(name) && !(name === "loading" && (tag === "img" || tag === "iframe"));
}

function appearsInJsx(node: ts.Node): boolean {
  let part = node;
  let parent: ts.Node | undefined = part.parent;
  while (parent) {
    if (ts.isJsxExpression(parent)) {
      const host = parent.parent;
      return ts.isJsxAttribute(host) ? displayedAttribute(host)
        : ts.isJsxElement(host) || ts.isJsxFragment(host);
    }
    if (ts.isJsxAttribute(parent)) return displayedAttribute(parent);
    if (!ts.isParenthesizedExpression(parent)
      && !(ts.isConditionalExpression(parent) && part !== parent.condition)) {
      if (!ts.isBinaryExpression(parent)) return false;
      const operator = parent.operatorToken.kind;
      if (operator !== ts.SyntaxKind.PlusToken && operator !== ts.SyntaxKind.BarBarToken
        && operator !== ts.SyntaxKind.QuestionQuestionToken
        && !(operator === ts.SyntaxKind.AmpersandAmpersandToken && part === parent.right)) return false;
    }
    part = parent;
    parent = part.parent;
  }
  return false;
}

function displayedLiteral(node: ts.Node): string {
  if (ts.isJsxText(node)) return node.text;
  if (!appearsInJsx(node)) return "";
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isTemplateExpression(node)) return [node.head.text, ...node.templateSpans.map((span) => span.literal.text)].join(" ");
  return "";
}

function inspectDirectory(root: string, dir: string, findings: string[]) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const filename = join(dir, entry.name);
    if (entry.isDirectory()) {
      inspectDirectory(root, filename, findings);
    } else if (entry.name.endsWith(".tsx")) {
      const source = ts.createSourceFile(filename, readFileSync(filename, "utf8"), ts.ScriptTarget.Latest, true);
      function inspect(node: ts.Node) {
        const literal = displayedLiteral(node).replace(/&(?:[a-z]+|#\d+);/gi, " ").trim().replace(/\s+/g, " ");
        if (/\b[A-Za-z][A-Za-z]+\b/.test(literal)
          && !brandNames.has(literal) && !literalExamples[basename(filename)]?.includes(literal)) {
          const line = source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1;
          findings.push(`${relative(root, filename)}:${line}: ${literal}`);
        }
        ts.forEachChild(node, inspect);
      }
      inspect(source);
    }
  }
}

test("JSX uses locale dictionaries for authored visible and accessible text", () => {
  const root = fileURLToPath(new URL("../src/", import.meta.url));
  const findings: string[] = [];
  inspectDirectory(root, root, findings);
  assert.deepEqual(findings.sort(), []);
});
