//! Models updated in place.
//!
//! A pane's rows are made afresh from the daemon's state on every
//! change. Handing Slint a new model each time would have it destroy
//! and make again every component a `for` builds from it: the detail
//! being looked at would scroll back to its top, and the control with
//! keyboard focus would be gone, after every change the daemon reports
//! and after every change made in a form. So where the rows are the
//! same things as before, their data is replaced in the model Slint
//! already has, and the components stay.

use slint::{Model as _, ModelRc, VecModel};

/// `new` as a model: the `current` one with its rows' data replaced,
/// if it has as many rows and each is the same thing as the one taking
/// its place by `same`; a new model otherwise.
pub(crate) fn sync<T: Clone + 'static>(
    current: &ModelRc<T>,
    new: Vec<T>,
    same: impl Fn(&T, &T) -> bool,
) -> ModelRc<T> {
    if let Some(rows) = current.as_any().downcast_ref::<VecModel<T>>()
        && rows.row_count() == new.len()
        && rows.iter().zip(&new).all(|(old, new)| same(&old, new))
    {
        for (at, row) in new.into_iter().enumerate() {
            rows.set_row_data(at, row);
        }
        return current.clone();
    }
    ModelRc::new(VecModel::from(new))
}

/// The selected index once a list's rows change, having been `was`
/// (-1 for none): the row of the same thing, where it is now (`found`);
/// for one that went, the row that took its place, or the last row when
/// it was the last, as a file manager or a mail client moves on to the
/// next item after a delete; none in an empty list, or where nothing was
/// selected.
pub(crate) fn selection_index(was: i32, found: Option<usize>, len: usize) -> i32 {
    let at = match (found, usize::try_from(was)) {
        (Some(at), _) => at,
        (None, Ok(was)) if len > 0 => was.min(len - 1),
        _ => return -1,
    };
    i32::try_from(at).unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_stays_on_its_row_and_moves_to_its_neighbor_when_it_goes() {
        // Its row moved: it follows.
        assert_eq!(selection_index(1, Some(3), 5), 3);
        // Its row went: the next takes its place, or the last when it
        // was the last, and none when no row is left.
        assert_eq!(selection_index(1, None, 4), 1);
        assert_eq!(selection_index(4, None, 4), 3);
        assert_eq!(selection_index(0, None, 0), -1);
        // Nothing selected stays so.
        assert_eq!(selection_index(-1, None, 4), -1);
    }

    #[test]
    fn the_same_rows_keep_their_model_and_other_rows_get_a_new_one() {
        let by_first = |a: &(i32, i32), b: &(i32, i32)| a.0 == b.0;
        let empty: ModelRc<(i32, i32)> = ModelRc::default();
        let first = sync(&empty, vec![(1, 10), (2, 20)], by_first);
        assert!(first != empty);
        // The same things with other data: the model stays, the data goes in.
        let second = sync(&first, vec![(1, 11), (2, 21)], by_first);
        assert!(second == first);
        assert_eq!(second.row_data(1), Some((2, 21)));
        // Another thing in a row's place, or another count: a new model.
        assert!(sync(&second, vec![(1, 11), (3, 30)], by_first) != second);
        assert!(sync(&second, vec![(1, 11)], by_first) != second);
    }
}
