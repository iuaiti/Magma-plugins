const SEPARATOR: &str = "; ";

pub struct Message<'a>(Box<dyn FnOnce() -> String + 'a>);

impl<'a> Message<'a> {
    pub fn new(text: impl FnOnce() -> String + 'a) -> Message<'a> {
        Message(Box::new(text))
    }

    pub fn render(self) -> String {
        (self.0)()
    }

    pub fn append(self, other: Message<'a>) -> Message<'a> {
        Message::new(move || format!("{}{SEPARATOR}{}", self.render(), other.render()))
    }

    fn detach<'b>(self) -> Message<'b> {
        let text = self.render();
        Message::new(move || text)
    }
}

pub enum DataResult<'a, T> {
    Success(T),
    Error(Message<'a>, Option<T>),
}

impl<'a, T> DataResult<'a, T> {
    pub fn error(text: impl FnOnce() -> String + 'a) -> DataResult<'a, T> {
        DataResult::Error(Message::new(text), None)
    }

    pub fn fixed(text: &'static str) -> DataResult<'a, T> {
        DataResult::error(move || text.to_owned())
    }

    pub fn is_success(&self) -> bool {
        matches!(self, DataResult::Success(_))
    }

    pub fn has_result_or_partial(&self) -> bool {
        matches!(self, DataResult::Success(_) | DataResult::Error(_, Some(_)))
    }

    pub fn result_or_partial(self) -> Option<T> {
        match self {
            DataResult::Success(value) | DataResult::Error(_, Some(value)) => Some(value),
            DataResult::Error(_, None) => None,
        }
    }

    pub fn from_result(result: Result<T, String>) -> DataResult<'a, T> {
        match result {
            Ok(value) => DataResult::Success(value),
            Err(text) => DataResult::error(move || text),
        }
    }

    pub fn into_result(self) -> Result<T, String> {
        match self {
            DataResult::Success(value) => Ok(value),
            DataResult::Error(message, _) => Err(message.render()),
        }
    }

    pub fn map<U>(self, convert: impl FnOnce(T) -> U) -> DataResult<'a, U> {
        match self {
            DataResult::Success(value) => DataResult::Success(convert(value)),
            DataResult::Error(message, partial) => DataResult::Error(message, partial.map(convert)),
        }
    }

    pub fn flat_map<U>(self, next: impl FnOnce(T) -> DataResult<'a, U>) -> DataResult<'a, U> {
        match self {
            DataResult::Success(value) => next(value),
            DataResult::Error(message, None) => DataResult::Error(message, None),
            DataResult::Error(message, Some(partial)) => match next(partial) {
                DataResult::Success(value) => DataResult::Error(message, Some(value)),
                DataResult::Error(second, partial) => DataResult::Error(message.append(second), partial),
            },
        }
    }

    pub fn with_partial(self, partial: T) -> DataResult<'a, T> {
        match self {
            DataResult::Success(value) => DataResult::Success(value),
            DataResult::Error(message, _) => DataResult::Error(message, Some(partial)),
        }
    }

    pub fn map_error(self, convert: impl FnOnce(String) -> String + 'a) -> DataResult<'a, T> {
        match self {
            DataResult::Success(value) => DataResult::Success(value),
            DataResult::Error(message, partial) => {
                DataResult::Error(Message::new(move || convert(message.render())), partial)
            }
        }
    }

    pub fn detach<'b>(self) -> DataResult<'b, T> {
        match self {
            DataResult::Success(value) => DataResult::Success(value),
            DataResult::Error(message, partial) => DataResult::Error(message.detach(), partial),
        }
    }
}

pub enum Either<A, B> {
    Left(A),
    Right(B),
}

impl<A> Either<A, A> {
    pub fn unwrap(self) -> A {
        match self {
            Either::Left(value) | Either::Right(value) => value,
        }
    }
}

pub fn either<'a, A, B>(
    first: DataResult<'a, A>,
    second: impl FnOnce() -> DataResult<'a, B>,
) -> DataResult<'a, Either<A, B>> {
    let first = first.map(Either::Left);
    if first.is_success() {
        return first;
    }
    let second = second().map(Either::Right);
    if second.is_success() {
        return second;
    }
    if first.has_result_or_partial() {
        return first;
    }
    if second.has_result_or_partial() {
        return second;
    }
    match (first, second) {
        (DataResult::Error(first, _), DataResult::Error(second, _)) => DataResult::error(move || {
            format!(
                "Failed to parse either. First: {}; Second: {}",
                first.render(),
                second.render()
            )
        }),
        (_, second) => second,
    }
}

#[derive(Default)]
pub struct Fields<'a> {
    messages: Vec<Message<'a>>,
    incomplete: bool,
}

impl<'a> Fields<'a> {
    pub fn new() -> Fields<'a> {
        Fields::default()
    }

    pub fn take<T>(&mut self, result: DataResult<'a, T>) -> Option<T> {
        match result {
            DataResult::Success(value) => Some(value),
            DataResult::Error(message, partial) => {
                self.messages.push(message);
                self.incomplete |= partial.is_none();
                partial
            }
        }
    }

    pub fn finish<T>(self, build: impl FnOnce() -> Option<T>) -> DataResult<'a, T> {
        let value = if self.incomplete { None } else { build() };
        let message = self.messages.into_iter().rev().reduce(Message::append);
        match (message, value) {
            (None, Some(value)) => DataResult::Success(value),
            (Some(message), partial) => DataResult::Error(message, partial),
            (None, None) => DataResult::fixed(""),
        }
    }
}
