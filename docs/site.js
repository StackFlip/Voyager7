// Picture viewers on the Introduction page, and a full-screen view for every
// picture in the documentation. Without JavaScript each viewer shows its first
// picture and the rest of the page is unchanged.
(function () {
    "use strict";

    function select(buttons, chosen) {
        buttons.forEach(function (button) {
            button.setAttribute("aria-selected", button === chosen ? "true" : "false");
        });
    }

    // Swap a picture without a flash: decode the new one first, then fade
    // it in over the old. A newer request wins over one still decoding.
    function swap(image, src, alt) {
        if (image.getAttribute("src") === src) {
            image.alt = alt;
            return;
        }
        var token = (image.v7Token || 0) + 1;
        image.v7Token = token;
        image.classList.add("v7-swapping");
        var next = new Image();
        next.src = src;
        var ready = next.decode ? next.decode() : Promise.resolve();
        ready.catch(function () {}).then(function () {
            if (image.v7Token !== token) {
                return;
            }
            image.src = src;
            image.alt = alt;
            requestAnimationFrame(function () {
                image.classList.remove("v7-swapping");
            });
        });
    }

    // Windows screenshots: version, Windows 7 theme, and tab bar.
    function windowsViewer(root) {
        var state = { os: "win10", theme: "aero", bar: "tabs" };
        var image = root.querySelector(".v7-stage img");
        var caption = root.querySelector(".v7-stage figcaption");
        var themes = root.querySelector(".v7-subtabs");
        var names = {
            win10: "Windows 10",
            aero: "Windows 7 with the Aero theme",
            basic: "Windows 7 with the Windows 7 Basic theme",
            classic: "Windows 7 with the Windows Classic theme"
        };
        function show() {
            var win7 = state.os === "win7";
            var key = win7 ? "win7-" + state.theme : "win10";
            var name = names[win7 ? state.theme : "win10"];
            swap(image, "images/" + key + "-" + state.bar + ".png",
                "Voyager7 on " + name + " running cmd, " +
                (state.bar === "tabs" ? "with the tab bar" : "without a tab bar"));
            caption.innerHTML = state.bar === "tabs"
                ? "<code>window-show-tab-bar = always</code>, the default."
                : "One tab with <code>window-show-tab-bar = auto</code>: no tab bar.";
            themes.classList.toggle("v7-away", !win7);
            themes.setAttribute("aria-hidden", win7 ? "false" : "true");
            themes.inert = !win7;
        }
        [["data-os", "os"], ["data-theme", "theme"], ["data-bar", "bar"]].forEach(function (pair) {
            var buttons = Array.prototype.slice.call(root.querySelectorAll("[" + pair[0] + "]"));
            buttons.forEach(function (button) {
                button.addEventListener("click", function () {
                    state[pair[1]] = button.getAttribute(pair[0]);
                    select(buttons, button);
                    show();
                });
            });
        });
        show();
        // Fetch the other pictures now, so every switch is instant.
        ["win10", "win7-aero", "win7-basic", "win7-classic"].forEach(function (key) {
            ["tabs", "no-tabs"].forEach(function (bar) {
                new Image().src = "images/" + key + "-" + bar + ".png";
            });
        });
    }

    // One picture per tab, each with its own caption.
    function picturesViewer(root) {
        var image = root.querySelector(".v7-stage img");
        var caption = root.querySelector(".v7-stage figcaption");
        var buttons = Array.prototype.slice.call(root.querySelectorAll("[data-shot]"));
        function show(button) {
            select(buttons, button);
            swap(image, "images/" + button.getAttribute("data-shot") + ".png",
                button.getAttribute("data-alt"));
            caption.innerHTML = button.getAttribute("data-caption");
        }
        buttons.forEach(function (button) {
            button.addEventListener("click", function () { show(button); });
            new Image().src = "images/" + button.getAttribute("data-shot") + ".png";
        });
    }

    // Full-screen view: click a picture, then click anywhere or press Escape.
    function zoom() {
        var overlay = document.createElement("div");
        overlay.className = "v7-zoom";
        overlay.setAttribute("role", "dialog");
        overlay.setAttribute("aria-modal", "true");
        overlay.setAttribute("aria-label", "Picture, full size");
        var large = document.createElement("img");
        var text = document.createElement("p");
        overlay.appendChild(large);
        overlay.appendChild(text);
        document.body.appendChild(overlay);
        var opener = null;
        function close() {
            overlay.classList.remove("v7-open");
            document.body.classList.remove("v7-zoomed");
            if (opener) {
                opener.focus({ preventScroll: true });
                opener = null;
            }
        }
        overlay.addEventListener("click", close);
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape" && overlay.classList.contains("v7-open")) {
                close();
            }
        });
        document.querySelectorAll("main img").forEach(function (image) {
            image.classList.add("v7-zoomable");
            image.tabIndex = 0;
            function open(event) {
                event.preventDefault();
                var figure = image.closest("figure");
                var caption = figure && figure.querySelector("figcaption");
                large.src = image.currentSrc || image.src;
                large.alt = image.alt;
                text.innerHTML = caption ? caption.innerHTML : "";
                opener = image;
                overlay.classList.add("v7-open");
                document.body.classList.add("v7-zoomed");
            }
            image.addEventListener("click", open);
            image.addEventListener("keydown", function (event) {
                if (event.key === "Enter" || event.key === " ") {
                    open(event);
                }
            });
        });
    }

    function start() {
        document.querySelectorAll(".v7-viewer[data-kind=windows]").forEach(windowsViewer);
        document.querySelectorAll(".v7-viewer[data-kind=pictures]").forEach(picturesViewer);
        zoom();
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", start);
    } else {
        start();
    }
})();
