use calcite_items::ItemStack;

use crate::ToolTest;
use crate::conditions::tool_matches;

#[derive(Default)]
pub struct Counters(Vec<i32>);

impl Counters {
    pub fn add(&mut self) -> usize {
        self.0.push(0);
        self.0.len() - 1
    }

    pub fn value(&self, counter: usize) -> i32 {
        self.0[counter]
    }
}

#[derive(Clone)]
pub struct Selector<'t> {
    filters: Vec<&'t ToolTest>,
    tracking: Option<(i32, usize)>,
}

impl<'t> Selector<'t> {
    pub fn any() -> Selector<'t> {
        Selector { filters: Vec::new(), tracking: None }
    }

    pub fn tracking(counter: usize) -> Selector<'t> {
        Selector { filters: Vec::new(), tracking: Some((i32::MAX, counter)) }
    }

    fn passes(&self, stack: &ItemStack) -> bool {
        self.filters.iter().all(|filter| tool_matches(filter, stack))
    }

    pub fn try_select(&self, stack: &ItemStack, counters: &mut Counters) -> bool {
        match self.tracking {
            None => self.passes(stack),
            Some((limit, counter)) => {
                if counters.0[counter] < limit && self.passes(stack) {
                    counters.0[counter] += 1;
                    return true;
                }
                false
            }
        }
    }

    pub fn filter<'u>(&self, filter: &'u ToolTest) -> Selector<'u>
    where
        't: 'u,
    {
        let mut filters: Vec<&'u ToolTest> = self.filters.clone();
        filters.push(filter);
        Selector { filters, tracking: self.tracking }
    }

    pub fn limit(&self, limit: i32, counters: &mut Counters) -> Selector<'t> {
        let tracking = match self.tracking {
            None => Some((limit, counters.add())),
            Some((current, counter)) if limit < current => Some((limit, counter)),
            kept => kept,
        };
        Selector { tracking, ..self.clone() }
    }
}
