#!/usr/bin/env python3
"""Check every link in the built documentation site (default build/book).

Offline: a relative link must name a file in the site and, with a #fragment,
an id in that page; a link to https://github.com/StackFlip/Voyager7/blob/main/
or /tree/main/ must name a path in this checkout. Other URLs are not fetched.
Exits 1 and lists each broken link."""
import html.parser
import pathlib
import sys
import urllib.parse

REPO = 'https://github.com/StackFlip/Voyager7/'


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = set()
        self.links = []
        self.base = None

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if 'id' in attrs:
            self.ids.add(attrs['id'])
        if tag == 'a' and 'name' in attrs:
            self.ids.add(attrs['name'])
        if tag == 'base' and attrs.get('href'):
            self.base = attrs['href']
        for key in ('href', 'src'):
            if attrs.get(key) and tag in ('a', 'link', 'script', 'img', 'iframe', 'source'):
                self.links.append(attrs[key])


def main():
    repo = pathlib.Path(__file__).resolve().parent.parent
    site = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else repo / 'build/book').resolve()
    pages = {}
    for path in site.rglob('*.html'):
        page = Page()
        page.feed(path.read_text(encoding='utf-8'))
        pages[path] = page
    broken = []
    checked = 0
    for path, page in sorted(pages.items()):
        for link in page.links:
            if link.startswith(REPO):
                rest = link[len(REPO):].split('#')[0]
                for prefix in ('blob/main/', 'tree/main/', 'edit/main/'):
                    if rest.startswith(prefix):
                        checked += 1
                        target = repo / urllib.parse.unquote(rest[len(prefix):])
                        if not target.exists():
                            broken.append((path, link, 'no such path in the repository'))
                continue
            parts = urllib.parse.urlsplit(link)
            if parts.scheme or parts.netloc or link.startswith('javascript:'):
                continue
            checked += 1
            # A bare #fragment is checked on its own page, even under the
            # 404 page's <base href="/">: it is mdBook's heading anchor.
            if not parts.path:
                target = path
            elif parts.path.startswith('/'):
                target = site / urllib.parse.unquote(parts.path.lstrip('/'))
            elif page.base == '/':
                target = site / urllib.parse.unquote(parts.path)
            else:
                target = path.parent / urllib.parse.unquote(parts.path)
            target = target.resolve()
            if target.is_dir():
                target = target / 'index.html'
            if not target.is_file() or not target.is_relative_to(site):
                broken.append((path, link, 'no such file'))
                continue
            fragment = urllib.parse.unquote(parts.fragment)
            if fragment and target.suffix == '.html':
                if fragment not in pages[target].ids:
                    broken.append((path, link, 'no such anchor'))
    for path, link, why in broken:
        print(f'{path.relative_to(site)}: {link}: {why}')
    print(f'{len(pages)} pages, {checked} links checked, {len(broken)} broken')
    sys.exit(1 if broken else 0)


main()
