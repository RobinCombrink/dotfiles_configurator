/// A list holding at least one element, so whatever needs one cannot be handed none.
///
/// ```
/// use non_empty::NonEmpty;
///
/// assert_eq!(NonEmpty::from_vec(Vec::<u8>::new()), None);
///
/// let held = NonEmpty::from_vec(vec![1, 2]).expect("two elements");
/// assert_eq!(held.followed_by(NonEmpty::of(3)).iter().copied().collect::<Vec<_>>(), [1, 2, 3]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonEmpty<T> {
    first: T,
    rest: Vec<T>,
}

impl<T> NonEmpty<T> {
    pub fn of(first: T) -> Self {
        NonEmpty {
            first,
            rest: Vec::new(),
        }
    }

    pub fn from_vec(items: Vec<T>) -> Option<Self> {
        let mut items = items.into_iter();
        let first = items.next()?;
        Some(NonEmpty {
            first,
            rest: items.collect(),
        })
    }

    /// ```
    /// use non_empty::NonEmpty;
    ///
    /// let held = NonEmpty::from_vec(vec![1, 2]).expect("two elements");
    ///
    /// assert_eq!(held.first(), &1);
    /// ```
    pub fn first(&self) -> &T {
        &self.first
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        std::iter::once(&self.first).chain(self.rest.iter())
    }

    pub fn followed_by(self, later: NonEmpty<T>) -> Self {
        let NonEmpty { first, mut rest } = self;
        rest.push(later.first);
        rest.extend(later.rest);
        NonEmpty { first, rest }
    }

    /// ```
    /// use non_empty::NonEmpty;
    ///
    /// let held = NonEmpty::from_vec(vec![1, 2]).expect("two elements");
    ///
    /// assert_eq!(held.map(|held| held * 10).iter().copied().collect::<Vec<_>>(), [10, 20]);
    /// ```
    pub fn map<U>(self, mut transformed: impl FnMut(T) -> U) -> NonEmpty<U> {
        let NonEmpty { first, rest } = self;
        NonEmpty {
            first: transformed(first),
            rest: rest.into_iter().map(transformed).collect(),
        }
    }
}
