use calcite_java::{hash_map_order, string_hash};

pub struct Problem {
    pub elements: Vec<String>,
    pub description: String,
    pub error: bool,
    pub unique: bool,
}

impl Problem {
    pub fn path(&self) -> String {
        self.elements.concat()
    }

    pub fn with_level(&self) -> String {
        let level = if self.error { "[Error]" } else { "[Warning]" };
        format!("{level} {}", self.description)
    }

    fn same(&self, other: &Problem) -> bool {
        !self.unique && !other.unique && self.error == other.error && self.description == other.description
    }
}

struct Node<'p> {
    element: &'p str,
    problems: Vec<&'p Problem>,
    children: Vec<Node<'p>>,
}

impl<'p> Node<'p> {
    fn new(element: &'p str) -> Node<'p> {
        Node { element, problems: Vec::new(), children: Vec::new() }
    }

    fn child(&mut self, element: &'p str) -> &mut Node<'p> {
        let index = match self.children.iter().position(|child| child.element == element) {
            Some(index) => index,
            None => {
                self.children.push(Node::new(element));
                self.children.len() - 1
            }
        };
        &mut self.children[index]
    }

    fn lines(&self) -> Vec<String> {
        match (self.problems.as_slice(), self.children.as_slice()) {
            ([], []) => Vec::new(),
            ([], [only]) => {
                let mut lines = only.lines();
                lines[0].insert_str(0, self.element);
                lines
            }
            ([only], []) => vec![format!("{}: {}", self.element, only.with_level())],
            (problems, children) => {
                let nested = children.iter().flat_map(Node::lines);
                let errors = problems.iter().filter(|problem| problem.error);
                let warnings = problems.iter().filter(|problem| !problem.error);
                let levelled = errors.chain(warnings).map(|problem| problem.with_level());
                let mut lines = vec![format!("{}:", self.element)];
                lines.extend(nested.chain(levelled).map(|line| format!("  {line}")));
                lines
            }
        }
    }
}

pub fn tree_report(problems: &[Problem]) -> String {
    let mut root = Node::new("");
    for problem in problems {
        let mut node = &mut root;
        for element in &problem.elements {
            node = node.child(element);
        }
        node.problems.push(problem);
    }
    root.lines().join("\n")
}

pub fn report(problems: &[Problem]) -> String {
    let mut grouped: Vec<(String, Vec<&Problem>)> = Vec::new();
    for problem in problems {
        let path = problem.path();
        match grouped.iter_mut().find(|(known, _)| *known == path) {
            Some((_, found)) if found.iter().any(|known| known.same(problem)) => {}
            Some((_, found)) => found.push(problem),
            None => grouped.push((path, vec![problem])),
        }
    }
    let hashes: Vec<i32> = grouped.iter().map(|(path, _)| string_hash(path)).collect();
    hash_map_order(&hashes)
        .into_iter()
        .map(|index| {
            let (path, found) = &grouped[index];
            let mut ordered = found.clone();
            ordered.sort_by_key(|problem| !problem.error);
            let levels: Vec<String> = ordered.iter().map(|problem| problem.with_level()).collect();
            format!(" at {path}: {}", levels.join("; "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
