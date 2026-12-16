// Checks the translation files (task i18n:check):
// - every language has exactly the keys of English (the source language);
// - ICU messages parse and use the same arguments in every language;
// - every key written in the code ("ns:key") exists, and every key is used.
// Dynamic keys are allowed as a template prefix: `common:errors.${code}`. An
// empty object in the English file reserves a prefix whose keys modules add
// later ("kinds": {}).
// The Go code (cmd/, internal/) is scanned too: it uses the same files for
// native texts.
//
// With --extract (task i18n:extract), the keys used in the code and missing
// from the files are added to every language with an empty value: the check
// then reports each empty translation until it is written.
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

import { parse, TYPE } from "@formatjs/icu-messageformat-parser";

const root = fileURLToPath(new URL("..", import.meta.url));
const localesDir = join(root, "src", "locales");
const SOURCE = "en";
const listUsed = process.argv.includes("--list-used");
const extract = process.argv.includes("--extract");

function flatten(tree, prefix = "") {
  return Object.entries(tree).flatMap(([key, value]) =>
    typeof value === "string" ? [[prefix + key, value]] : flatten(value, `${prefix}${key}.`),
  );
}

/** Paths of the empty objects of a tree, as key prefixes ("jobs.kinds."). */
function emptyObjects(tree, prefix = "") {
  return Object.entries(tree).flatMap(([key, value]) => {
    if (typeof value === "string") return [];
    const path = `${prefix}${key}.`;
    return Object.keys(value).length === 0 ? [path] : emptyObjects(value, path);
  });
}

function argumentsOf(message) {
  const names = new Set();
  const walk = (elements) => {
    for (const element of elements) {
      if ("value" in element && element.type !== TYPE.literal && element.type !== TYPE.pound) {
        names.add(element.value);
      }
      if (element.options) {
        for (const option of Object.values(element.options)) walk(option.value);
      }
      if (element.children) walk(element.children);
    }
  };
  walk(parse(message, { ignoreTag: true }));
  return [...names].sort().join(",");
}

const languages = readdirSync(localesDir).filter((name) =>
  statSync(join(localesDir, name)).isDirectory(),
);
const catalogs = Object.fromEntries(
  languages.map((language) => {
    const entries = readdirSync(join(localesDir, language))
      .filter((file) => file.endsWith(".json"))
      .flatMap((file) => {
        const namespace = file.replace(/\.json$/, "");
        const tree = JSON.parse(readFileSync(join(localesDir, language, file), "utf8"));
        return flatten(tree).map(([key, value]) => [`${namespace}:${key}`, value]);
      });
    return [language, new Map(entries)];
  }),
);

const reserved = new Set(
  readdirSync(join(localesDir, SOURCE))
    .filter((file) => file.endsWith(".json"))
    .flatMap((file) => {
      const namespace = file.replace(/\.json$/, "");
      const tree = JSON.parse(readFileSync(join(localesDir, SOURCE, file), "utf8"));
      return emptyObjects(tree).map((path) => `${namespace}:${path}`);
    }),
);

const errors = [];
const source = catalogs[SOURCE];
if (!source) {
  errors.push(`missing source language "${SOURCE}"`);
}

const namespaces = new Set([...(source?.keys() ?? [])].map((key) => key.split(":")[0]));

// 1. Same keys and same ICU arguments in every language.
for (const language of languages) {
  const catalog = catalogs[language];
  for (const [key, message] of catalog) {
    if (message.trim() === "") {
      errors.push(`${language} ${key}: empty translation`);
      continue;
    }
    let args;
    try {
      args = argumentsOf(message);
    } catch (error) {
      errors.push(`${language} ${key}: invalid ICU message (${error.message})`);
      continue;
    }
    if (language === SOURCE) continue;
    if (!source.has(key)) {
      errors.push(`${language} ${key}: not in ${SOURCE}`);
      continue;
    }
    let sourceArgs = "";
    try {
      sourceArgs = argumentsOf(source.get(key));
    } catch {
      /* reported with the source language */
    }
    if (args !== sourceArgs) {
      errors.push(`${language} ${key}: arguments {${args}} differ from ${SOURCE} {${sourceArgs}}`);
    }
  }
  if (language !== SOURCE) {
    for (const key of source.keys()) {
      if (!catalog.has(key)) errors.push(`${language} ${key}: missing translation`);
    }
  }
}

// 2. Keys used in the code.
function sourceFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      return ["locales", "mocks", "test"].includes(name) ? [] : sourceFiles(path);
    }
    return /\.(ts|tsx)$/.test(name) && !/\.test\.tsx?$/.test(name) ? [path] : [];
  });
}

const ns = [...namespaces].join("|");
// A key never ends with a dot: "ns:prefix." is a dynamic prefix (Go).
const literal = new RegExp(`["'\`]((?:${ns}):[A-Za-z0-9_.-]*[A-Za-z0-9_-])["'\`]`, "g");
const dynamic = new RegExp(`\`((?:${ns}):[A-Za-z0-9_.-]*)\\$\\{`, "g");
// Go: "common:errors." + code
const goDynamic = new RegExp(`"((?:${ns}):[A-Za-z0-9_.-]*\\.)"\\s*\\+`, "g");
function goFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return goFiles(path);
    return name.endsWith(".go") && !name.endsWith("_test.go") ? [path] : [];
  });
}

const used = new Map();
const prefixes = new Set();
for (const file of sourceFiles(join(root, "src"))) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(literal)) used.set(match[1], relative(root, file));
  for (const match of text.matchAll(dynamic)) prefixes.add(match[1]);
}
const repository = join(root, "..");
for (const file of ["cmd", "internal"].flatMap((dir) => goFiles(join(repository, dir)))) {
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(literal)) used.set(match[1], relative(repository, file));
  for (const match of text.matchAll(goDynamic)) prefixes.add(match[1]);
}

if (listUsed) {
  console.log([...used.keys()].sort().join("\n"));
  console.log([...prefixes].map((p) => `${p}*`).join("\n"));
  process.exit(0);
}

if (extract) {
  const missing = [...used.keys()].filter((key) => !source?.has(key)).sort();
  for (const language of languages) {
    const byNamespace = Map.groupBy(missing, (key) => key.split(":")[0]);
    for (const [namespace, keys] of byNamespace) {
      const file = join(localesDir, language, `${namespace}.json`);
      const tree = JSON.parse(readFileSync(file, "utf8"));
      for (const key of keys) {
        const path = key.slice(namespace.length + 1).split(".");
        let node = tree;
        for (const part of path.slice(0, -1)) {
          if (typeof node[part] !== "object") node[part] = {};
          node = node[part];
        }
        node[path.at(-1)] = "";
      }
      writeFileSync(file, `${JSON.stringify(tree, null, 2)}\n`);
    }
  }
  console.log(
    missing.length === 0
      ? "✓ No key to extract."
      : `Added ${String(missing.length)} key(s) to every language, to translate:\n${missing.join("\n")}`,
  );
  process.exit(0);
}

for (const [key, file] of used) {
  if (!source?.has(key)) errors.push(`${file}: unknown key ${key}`);
}
for (const key of source?.keys() ?? []) {
  if (!used.has(key) && ![...prefixes].some((prefix) => key.startsWith(prefix))) {
    errors.push(`${SOURCE} ${key}: unused key`);
  }
}
for (const prefix of prefixes) {
  if (!reserved.has(prefix) && ![...(source?.keys() ?? [])].some((key) => key.startsWith(prefix))) {
    errors.push(`dynamic key prefix ${prefix} matches no key`);
  }
}

if (errors.length > 0) {
  console.error(errors.map((error) => `✗ ${error}`).join("\n"));
  console.error(`\n${String(errors.length)} translation problem(s).`);
  process.exit(1);
}
console.log(
  `✓ ${String(source.size)} keys, ${String(languages.length)} languages (${languages.join(", ")}), all used and translated.`,
);
