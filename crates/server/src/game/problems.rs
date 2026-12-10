use calcite_codec::DataResult;
use calcite_nbt::Tag;
use calcite_world::load_problems::field_problem;

const WARNING: &str = "[Warning] ";

#[derive(Default)]
struct Node {
    element: String,
    problems: Vec<String>,
    children: Vec<Node>,
}

#[derive(Default)]
pub struct Problems {
    root: Node,
    path: Vec<String>,
}

impl Problems {
    pub fn new(root: &str) -> Problems {
        Problems { root: Node { element: root.to_owned(), ..Node::default() }, path: Vec::new() }
    }

    pub fn rename_root(&mut self, root: String) {
        self.root.element = root;
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_empty()
    }

    pub fn report(&mut self, description: String) {
        let mut node = &mut self.root;
        for element in &self.path {
            let index = match node.children.iter().position(|child| &child.element == element) {
                Some(index) => index,
                None => {
                    node.children.push(Node { element: element.clone(), ..Node::default() });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[index];
        }
        node.problems.push(description);
    }

    pub fn within<T>(&mut self, element: String, run: impl FnOnce(&mut Problems) -> T) -> T {
        self.path.push(element);
        let result = run(self);
        self.path.pop();
        result
    }

    pub fn read<T>(&mut self, name: &str, tag: &Tag, result: DataResult<'_, T>) -> Option<T> {
        match result {
            DataResult::Success(value) => Some(value),
            DataResult::Error(message, partial) => {
                self.report(field_problem(name, tag, &message.render()));
                partial
            }
        }
    }

    pub fn tree(&self) -> String {
        self.root.lines().join("\n")
    }
}

impl Node {
    fn is_empty(&self) -> bool {
        self.problems.is_empty() && self.children.iter().all(Node::is_empty)
    }

    fn lines(&self) -> Vec<String> {
        match (self.problems.as_slice(), self.children.len()) {
            ([], 0) => Vec::new(),
            ([], 1) => {
                let mut lines = self.children[0].lines();
                if let Some(first) = lines.first_mut() {
                    first.insert_str(0, &self.element);
                }
                lines
            }
            ([only], 0) => vec![format!("{}: {WARNING}{only}", self.element)],
            (problems, _) => {
                let mut lines = vec![format!("{}:", self.element)];
                let nested = self.children.iter().flat_map(Node::lines).chain(problems.iter().map(|problem| format!("{WARNING}{problem}")));
                lines.extend(nested.map(|line| format!("  {line}")));
                lines
            }
        }
    }
}
