const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { resolve } = require("node:path");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const theme = readFileSync(resolve(__dirname, "../docs/guide/theme/operandi.js"), "utf8");
const physicsMarker = " requires-feature: physics ";

function openPage(path, { comments = [], storage = new Map() } = {}) {
    const banners = [];
    const heading = { textContent: "Guide page", after: banner => banners.push(banner) };
    const main = { querySelector: () => heading, appendChild() {} };
    const location = new URL(path, "https://operandi3d.org");
    let redirectedTo;
    location.replace = target => { redirectedTo = target; };
    runInNewContext(theme, {
        URLSearchParams,
        location,
        sessionStorage: {
            getItem: key => storage.get(key) ?? null,
            setItem: (key, value) => storage.set(key, value),
        },
        NodeFilter: { SHOW_COMMENT: 128 },
        document: {
            querySelector: () => main,
            createTreeWalker: () => {
                let index = 0;
                return {
                    nextNode() {
                        if (index === comments.length) return null;
                        this.currentNode = { data: comments[index++] };
                        return this.currentNode;
                    },
                };
            },
            createElement: tag => ({ tag }),
        },
    });
    return { banners, redirectedTo };
}

test("only marked pages show a banner when the build lacks their feature", () => {
    const comments = [" help-ids: operandi.physics.makeDynamic ", physicsMarker];
    const path = "/guide/test/animation/rigid-body-physics.html";
    assert.deepEqual(openPage(path + "?app-features=painting", { comments }).banners, [{
        tag: "aside",
        className: "guide-build-notice",
        textContent: "Not in this build yet",
    }]);
    assert.deepEqual(openPage(path + "?app-features=painting,physics", { comments }).banners, []);
    assert.deepEqual(openPage(path, { comments }).banners, []);
    assert.deepEqual(openPage("/guide/test/?app-features=").banners, []);
});

test("navigation keeps the build list and a new app link replaces it", () => {
    const storage = new Map();
    const comments = [physicsMarker];
    openPage("/guide/test/?app-features=physics", { storage });
    assert.equal(openPage("/guide/test/animation/cloth.html", { storage, comments }).banners.length, 0);
    openPage("/guide/test/?app-features=", { storage });
    assert.equal(openPage("/guide/test/animation/cloth.html", { storage, comments }).banners.length, 1);
});

test("context help keeps the build list when an unknown help ID goes to search", () => {
    const { redirectedTo } = openPage("/guide/test/go/Items%20List/?app-features=");
    assert.equal(redirectedTo, "/guide/test/?app-features=&search=Items+List");
});
