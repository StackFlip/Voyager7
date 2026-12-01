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
            var key = state.os === "win10" ? "win10" : "win7-" + state.theme;
            var name = names[state.os === "win10" ? "win10" : state.theme];
            image.src = "images/" + key + "-" + state.bar + ".png";
            image.alt = "Voyager7 on " + name + " running cmd, " +
                (state.bar === "tabs" ? "with the tab bar" : "without a tab bar");
            caption.innerHTML = state.bar === "tabs"
                ? "<code>window-show-tab-bar = always</code>, the default."
                : "One tab with <code>window-show-tab-bar = auto</code>: no tab bar.";
            themes.hidden = state.os !== "win7";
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
    }

    // One picture per tab, each with its own caption.
    function picturesViewer(root) {
        var image = root.querySelector(".v7-stage img");
        var caption = root.querySelector(".v7-stage figcaption");
        var buttons = Array.prototype.slice.call(root.querySelectorAll("[data-shot]"));
        function show(button) {
            select(buttons, button);
            image.src = "images/" + button.getAttribute("data-shot") + ".png";
            image.alt = button.getAttribute("data-alt");
            caption.innerHTML = button.getAttribute("data-caption");
        }
        buttons.forEach(function (button) {
            button.addEventListener("click", function () { show(button); });
        });
        if (buttons.length) {
            show(buttons[0]);
        }
    }

    // Full-screen view: click a picture, then click anywhere or press Escape.
    function zoom() {
        var overlay = document.createElement("div");
        overlay.className = "v7-zoom";
        overlay.setAttribute("role", "dialog");
        overlay.setAttribute("aria-modal", "true");
        overlay.hidden = true;
        var large = document.createElement("img");
        overlay.appendChild(large);
        document.body.appendChild(overlay);
        function close() {
            overlay.hidden = true;
            document.body.classList.remove("v7-zoomed");
        }
        overlay.addEventListener("click", close);
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape" && !overlay.hidden) {
                close();
            }
        });
        document.querySelectorAll("main img").forEach(function (image) {
            image.classList.add("v7-zoomable");
            image.addEventListener("click", function (event) {
                event.preventDefault();
                large.src = image.currentSrc || image.src;
                large.alt = image.alt;
                overlay.hidden = false;
                document.body.classList.add("v7-zoomed");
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
