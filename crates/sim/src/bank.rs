//! The bank: the mayor borrows to get out of debt and pays it back month by month.
//!
//! One loan at a time, which may be raised up to a limit. No city is ever stuck for good, because even
//! one that earns nothing may borrow a little.

use crate::{City, Stats};

/// Percent a year on what is still owed.
pub const INTEREST: i64 = 3;
/// Months to pay a loan back. Borrowing more starts them again.
pub const LOAN_MONTHS: u32 = 60;
/// What any city may borrow, however little it earns.
pub const SMALLEST_LIMIT: i64 = 10_000;
/// Months of tax the bank lends at most.
const MONTHS_OF_INCOME: i64 = 12;
/// What one press of a button borrows or pays back.
pub const LOAN_STEP: i64 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loan {
    pub owed: i64,
    /// Payments still to make.
    pub months: u32,
}

impl Loan {
    fn interest(&self) -> i64 {
        // Rounded up, so a small rest still costs something and is paid off in the end.
        ceiling(self.owed * INTEREST, 100 * 12)
    }

    fn share(&self) -> i64 {
        ceiling(self.owed, self.months.max(1) as i64)
    }

    /// Paid each month: the interest and a share of what is owed.
    pub fn payment(&self) -> i64 {
        self.interest() + self.share()
    }
}

/// Division rounded up, for amounts above zero.
fn ceiling(amount: i64, by: i64) -> i64 {
    (amount + by - 1) / by
}

impl City {
    pub fn loan(&self) -> Option<Loan> {
        self.loan
    }

    /// The most the city may owe, from what it earns now, in whole steps.
    pub fn loan_limit(&self, stats: &Stats) -> i64 {
        (stats.income * MONTHS_OF_INCOME / LOAN_STEP * LOAN_STEP).max(SMALLEST_LIMIT)
    }

    /// How much more the bank would lend.
    pub fn may_borrow(&self) -> i64 {
        let owed = self.loan.map_or(0, |loan| loan.owed);
        (self.loan_limit(&self.stats()) - owed).max(0)
    }

    pub(crate) fn lend(&mut self, amount: i64) {
        let owed = self.loan.map_or(0, |loan| loan.owed) + amount;
        self.loan = Some(Loan { owed, months: LOAN_MONTHS });
    }

    /// Pays back early. What is left is spread over the months that remain.
    pub(crate) fn pay_back(&mut self, amount: i64) {
        self.loan = self.loan.map(|loan| Loan { owed: loan.owed - amount, ..loan }).filter(|l| l.owed > 0);
    }

    /// At the end of the month, after the payment has been taken with the rest of the balance.
    pub(crate) fn pay_instalment(&mut self) {
        self.loan = self.loan.and_then(|loan| {
            let owed = loan.owed - loan.share();
            (owed > 0).then(|| Loan { owed, months: loan.months.saturating_sub(1).max(1) })
        });
    }

    /// Only for loading saves. False if the loan makes no sense.
    pub(crate) fn owe(&mut self, owed: i64, months: u32) -> bool {
        let good = (1..1 << 40).contains(&owed) && (1..=LOAN_MONTHS).contains(&months);
        if good {
            self.loan = Some(Loan { owed, months });
        }
        good
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Pos, Refused, Road, STARTING_FUNDS};

    #[test]
    fn a_loan_is_paid_back_with_interest_in_five_years() {
        let mut city = City::flat(8, 8);
        city.apply(Command::Borrow(SMALLEST_LIMIT)).unwrap();
        assert_eq!(city.funds(), STARTING_FUNDS + 10_000);
        assert_eq!(city.loan().unwrap().payment(), 25 + 167);
        assert_eq!(city.stats().loan, 192);
        let mut paid = 0;
        for _ in 0..LOAN_MONTHS * crate::growth::DAYS_PER_MONTH {
            let before = city.funds();
            city.tick(&[]);
            paid += before - city.funds();
        }
        assert_eq!(city.loan(), None);
        // 3% a year on what is still owed, about half of it on average.
        assert!((10_750..10_850).contains(&paid), "{paid}");
    }

    #[test]
    fn the_bank_lends_up_to_a_limit_and_takes_back_what_is_owed() {
        let mut city = City::flat(8, 8);
        assert_eq!(city.may_borrow(), SMALLEST_LIMIT);
        assert_eq!(city.check(&Command::Borrow(SMALLEST_LIMIT + 1)), Err(Refused::OverLimit));
        assert_eq!(city.check(&Command::Borrow(0)), Err(Refused::OverLimit));
        assert_eq!(city.apply(Command::Repay(1)), Err(Refused::NothingOwed));
        city.apply(Command::Borrow(6_000)).unwrap();
        city.apply(Command::Borrow(4_000)).unwrap();
        assert_eq!(city.may_borrow(), 0);
        assert_eq!(city.apply(Command::Repay(10_001)), Err(Refused::NothingOwed));
        city.set_funds(500);
        assert_eq!(city.apply(Command::Repay(1_000)), Err(Refused::TooExpensive));
        city.set_funds(20_000);
        city.apply(Command::Repay(10_000)).unwrap();
        assert_eq!((city.loan(), city.funds()), (None, 10_000));
    }

    #[test]
    fn a_city_in_debt_may_still_bulldoze() {
        let mut city = City::flat(8, 8);
        city.apply(Command::Road(Road::Street, Pos::new(1, 1))).unwrap();
        city.set_funds(-500);
        assert_eq!(city.apply(Command::Road(Road::Street, Pos::new(2, 1))), Err(Refused::TooExpensive));
        city.apply(Command::Bulldoze(Pos::new(1, 1))).unwrap();
        assert!(city.funds() < -500 && !city.is_road(Pos::new(1, 1)));
    }

    #[test]
    fn loans_are_saved() {
        let mut city = City::flat(4, 4);
        city.apply(Command::Borrow(3_000)).unwrap();
        city.pay_instalment();
        let loaded = City::from_text(&city.to_text()).unwrap();
        assert_eq!(loaded.loan(), Some(Loan { owed: 2_950, months: 59 }));
        let damaged = city.to_text().replace("loan 2950 59", "loan 2950 600");
        assert!(City::from_text(&damaged).is_err());
    }
}
