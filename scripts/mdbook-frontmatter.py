#!/usr/bin/env python3
"""mdBook preprocessor: show a page's YAML front matter (the ADRs' status,
date and approval) as one line under its title instead of as raw text."""
import json
import re
import sys

FRONT = re.compile(r'\A---\n(.*?)\n---\n+', re.S)


def line(fields):
    parts = []
    for raw in fields.splitlines():
        key, _, value = raw.partition(':')
        value = value.strip()
        value = {'true': 'yes', 'false': 'no'}.get(value, value)
        parts.append(f'{key.strip().replace("-", " ").capitalize()}: {value}')
    return '*' + '. '.join(parts) + '.*'


def chapter(item):
    content = item.get('content', '')
    match = FRONT.match(content)
    if match:
        body = content[match.end():]
        title, newline, rest = body.partition('\n')
        if title.startswith('# '):
            item['content'] = f'{title}\n\n{line(match[1])}\n{newline}{rest}'
        else:
            item['content'] = f'{line(match[1])}\n\n{body}'
    for sub in item.get('sub_items', []):
        visit(sub)


def visit(entry):
    if isinstance(entry, dict) and 'Chapter' in entry:
        chapter(entry['Chapter'])


def main():
    if len(sys.argv) > 1 and sys.argv[1] == 'supports':
        sys.exit(0)
    _, book = json.load(sys.stdin)
    for entry in book.get('items', book.get('sections', [])):
        visit(entry)
    json.dump(book, sys.stdout)


main()
