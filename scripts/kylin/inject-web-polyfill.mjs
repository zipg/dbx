#!/usr/bin/env node
// 给 dist-kylin/index.html 注入 ES5 polyfill，补齐 JSC 2.38（WebKitGTK 4.0）缺失的
// Array.prototype.toSorted/toReversed/toSpliced/with、Object/Map.groupBy、
// Promise.withResolvers。
//
// 为什么要构建期注入而不是运行时：外壳用的是 WebContext（没有 UserContentManager），
// 运行时 run_javascript 无法保证早于页面脚本执行；而内联经典脚本在 <head> 里会先于
// vite 产出的 type=module 脚本（module 默认 defer）执行，顺序是确定的。
//
// 幂等：已注入（存在 marker）则跳过。用法：
//   node scripts/kylin/inject-web-polyfill.mjs --dir dist-kylin
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const MARKER = "dbx-kylin-polyfill";

const POLYFILL = `<script id="${MARKER}">/* DBX: WebKitGTK 2.38 (JSC/Safari 16.0) ES2023 shims */
(function () {
  var define = function (target, name, fn) {
    if (typeof target[name] === "function") return;
    try {
      Object.defineProperty(target, name, { configurable: true, writable: true, value: fn });
    } catch (ignored) {
      target[name] = fn;
    }
  };
  define(Array.prototype, "toSorted", function (compare) {
    var copy = this.slice();
    copy.sort(compare);
    return copy;
  });
  define(Array.prototype, "toReversed", function () {
    return this.slice().reverse();
  });
  define(Array.prototype, "toSpliced", function (start, deleteCount) {
    var copy = this.slice();
    var args = Array.prototype.slice.call(arguments);
    Array.prototype.splice.apply(copy, args);
    return copy;
  });
  define(Array.prototype, "with", function (index, value) {
    var copy = this.slice();
    var i = index < 0 ? copy.length + index : index;
    if (i < 0 || i >= copy.length) throw new RangeError("Invalid index");
    copy[i] = value;
    return copy;
  });
  var group = function (items, callback) {
    var result = {};
    var array = Array.prototype.slice.call(items);
    for (var i = 0; i < array.length; i++) {
      var key = callback(array[i], i);
      if (!Object.prototype.hasOwnProperty.call(result, key)) result[key] = [];
      result[key].push(array[i]);
    }
    return result;
  };
  if (typeof Object.groupBy !== "function") Object.groupBy = group;
  if (typeof Map.groupBy !== "function") {
    Map.groupBy = function (items, callback) {
      var result = new Map();
      var array = Array.prototype.slice.call(items);
      for (var i = 0; i < array.length; i++) {
        var key = callback(array[i], i);
        if (!result.has(key)) result.set(key, []);
        result.get(key).push(array[i]);
      }
      return result;
    };
  }
  if (typeof Promise.withResolvers !== "function") {
    Promise.withResolvers = function () {
      var deferred = {};
      deferred.promise = new Promise(function (resolve, reject) {
        deferred.resolve = resolve;
        deferred.reject = reject;
      });
      return deferred;
    };
  }
})();
</script>
`;

function parseArgs(argv) {
  const args = { dir: "dist-kylin" };
  for (let index = 0; index < argv.length; index++) {
    if (argv[index] === "--dir") args.dir = argv[++index];
    else if (argv[index] === "-h" || argv[index] === "--help") {
      console.log("usage: inject-web-polyfill.mjs [--dir dist-kylin]");
      process.exit(0);
    }
  }
  return args;
}

const { dir } = parseArgs(process.argv.slice(2));
const indexPath = path.join(dir, "index.html");

const html = await readFile(indexPath, "utf8");
if (html.includes(`id="${MARKER}"`)) {
  console.log("inject-web-polyfill: 已注入，跳过");
  process.exit(0);
}

const headMatch = html.match(/<head[^>]*>/i);
if (!headMatch) {
  console.error(`inject-web-polyfill: ${indexPath} 里找不到 <head>`);
  process.exit(1);
}
const insertAt = headMatch.index + headMatch[0].length;
const patched = `${html.slice(0, insertAt)}\n${POLYFILL}${html.slice(insertAt)}`;

await writeFile(indexPath, patched);

// 校验：polyfill 必须排在所有 type=module 脚本之前
const polyfillAt = patched.indexOf(`id="${MARKER}"`);
const firstModuleAt = patched.search(/<script[^>]*type="module"/i);
if (firstModuleAt !== -1 && polyfillAt > firstModuleAt) {
  console.error("inject-web-polyfill: 注入位置晚于 module 脚本，执行顺序无保证");
  process.exit(1);
}
console.log("inject-web-polyfill: 已注入 ES2023 shims");
