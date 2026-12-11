import re
import sys

TOKEN = re.compile(r'\s*("(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'|[{}\[\],:;]|[^{}\[\],:;\s"\']+)')


def tokens(text):
    position = 0
    found = []
    while position < len(text):
        match = TOKEN.match(text, position)
        if not match:
            raise ValueError(text[position:])
        found.append(match.group(1))
        position = match.end()
        while position < len(text) and text[position].isspace():
            position += 1
    return found


def parse(items, at):
    token = items[at]
    if token == '{':
        entries = []
        at += 1
        while items[at] != '}':
            key = items[at]
            if items[at + 1] != ':':
                raise ValueError('expected a colon')
            value, at = parse(items, at + 2)
            entries.append(key + ': ' + value)
            if items[at] == ',':
                at += 1
        return '{' + ', '.join(sorted(entries)) + '}', at + 1
    if token == '[':
        values = []
        at += 1
        if at + 1 < len(items) and items[at + 1] == ';':
            values.append(items[at] + ';')
            at += 2
        while items[at] != ']':
            value, at = parse(items, at)
            values.append(value)
            if items[at] == ',':
                at += 1
        return '[' + ', '.join(values) + ']', at + 1
    return token, at + 1


def canonical(line):
    start = min((index for index in (line.find('{'), line.find('[')) if index >= 0), default=-1)
    if start < 0:
        return line
    try:
        items = tokens(line[start:])
        value, end = parse(items, 0)
    except (ValueError, IndexError):
        return line
    if end != len(items):
        return line
    return line[:start] + value


for line in sys.stdin:
    print(canonical(line.rstrip('\n')))
