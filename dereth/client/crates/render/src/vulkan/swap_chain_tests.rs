//! The swap chain's book against a device whose chains are numbers, which keeps count of the
//! chain each make is handed, the chain each acquire is made from, and the chains destroyed.

use std::collections::VecDeque;

use crate::vulkan::swap_chain::{Acquired, ChainBook, ChainDevice, Presented};
use crate::RenderError;

/// How the device answers a make.
#[derive(Debug, Clone, Copy)]
enum Make {
    Chain,
    NoExtent,
    Fail,
    Lost,
}

/// The image an acquire answers once the queued answers run out.
const IMAGE: Acquired = Acquired::Image {
    index: 0,
    suboptimal: false,
};

/// A device that keeps the rules a driver relies on: a chain handed over to be replaced is
/// retired, whether or not the new one is made, and a retired or destroyed chain is never handed
/// over or acquired from again. Chains are numbered from 1 in the order they are made.
#[derive(Debug, Default)]
struct Driver {
    made: u32,
    /// Answers to the makes to come; a chain once they run out.
    makes: VecDeque<Make>,
    /// Answers to the acquires to come; [`IMAGE`] once they run out.
    acquires: VecDeque<Acquired>,
    /// The chain each make that reached the driver was handed, in order.
    handed_over: Vec<Option<u32>>,
    retired: Vec<u32>,
    destroyed: Vec<u32>,
    acquired_from: Vec<u32>,
}

impl ChainDevice for Driver {
    type Chain = u32;

    fn make(&mut self, old: Option<&u32>) -> Result<Option<u32>, RenderError> {
        let answer = self.makes.pop_front().unwrap_or(Make::Chain);
        if matches!(answer, Make::NoExtent) {
            return Ok(None);
        }
        if let Some(&old) = old {
            assert!(
                !self.retired.contains(&old),
                "chain {old} was handed over again after it was retired"
            );
            assert!(
                !self.destroyed.contains(&old),
                "chain {old} was handed over after it was destroyed"
            );
            self.retired.push(old);
        }
        self.handed_over.push(old.copied());
        match answer {
            Make::Chain => {
                self.made += 1;
                Ok(Some(self.made))
            }
            Make::Fail => Err(RenderError::Device(
                "vkCreateSwapchainKHR: ERROR_OUT_OF_DEVICE_MEMORY".into(),
            )),
            Make::Lost => Err(RenderError::DeviceLost {
                reason: "vkCreateSwapchainKHR: ERROR_DEVICE_LOST".into(),
            }),
            Make::NoExtent => unreachable!("answered above"),
        }
    }

    fn acquire(&mut self, chain: &u32) -> Result<Acquired, RenderError> {
        assert!(
            !self.retired.contains(chain),
            "acquired from chain {chain} after it was retired"
        );
        assert!(
            !self.destroyed.contains(chain),
            "acquired from chain {chain} after it was destroyed"
        );
        self.acquired_from.push(*chain);
        Ok(self.acquires.pop_front().unwrap_or(IMAGE))
    }

    fn destroy(&mut self, chain: u32) -> Result<(), RenderError> {
        assert!(
            !self.destroyed.contains(&chain),
            "chain {chain} destroyed twice"
        );
        self.destroyed.push(chain);
        Ok(())
    }
}

/// A book holding chain 1, made from nothing.
fn started(driver: &mut Driver) -> ChainBook<u32> {
    let mut book = ChainBook::default();
    book.remake_now(driver).expect("the first chain is made");
    assert_eq!(book.held(), Some(&1));
    book
}

/// One frame: acquire, and present what was acquired with `answer`.
fn frame(book: &mut ChainBook<u32>, driver: &mut Driver, answer: Presented) -> Option<u32> {
    let acquired = book.acquire(driver).expect("no lost device here");
    if acquired.is_some() {
        book.presented(answer);
    }
    acquired
}

const SHOWN: Presented = Presented::Shown { suboptimal: false };
const SUBOPTIMAL: Presented = Presented::Shown { suboptimal: true };

#[test]
fn a_chain_retired_by_a_failed_make_is_destroyed_and_later_frames_make_one_from_nothing() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);

    // The chain goes out of date, and making its replacement fails: the chain handed over is
    // retired by that make, so it is destroyed rather than kept.
    driver.acquires.push_back(Acquired::OutOfDate);
    driver.makes.push_back(Make::Fail);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), None);
    assert_eq!(book.held(), None);
    assert_eq!(driver.destroyed, [1]);

    // Every later frame tries again from nothing, until a chain is made, and presents on it.
    driver.makes.extend([Make::Fail, Make::Fail]);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), None);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), None);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(book.held(), Some(&2));
    assert_eq!(driver.handed_over, [None, Some(1), None, None, None]);
    assert_eq!(driver.acquired_from, [1, 2]);

    // And then nothing more is made.
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over.len(), 5);
    assert_eq!(driver.acquired_from, [1, 2, 2]);
}

#[test]
fn an_out_of_date_acquire_makes_the_chain_again_and_acquires_from_the_new_one_in_the_same_frame() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    driver.acquires.push_back(Acquired::OutOfDate);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [1, 2]);
    assert_eq!(driver.destroyed, [1]);

    // A new chain that is out of date already is left for the next frame to make again.
    driver
        .acquires
        .extend([Acquired::OutOfDate, Acquired::OutOfDate]);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), None);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1), Some(2), Some(3)]);
    assert_eq!(driver.acquired_from, [1, 2, 2, 3, 4]);
}

#[test]
fn an_out_of_date_present_makes_the_chain_again_before_the_next_acquire() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    assert_eq!(frame(&mut book, &mut driver, Presented::OutOfDate), Some(0));
    assert_eq!(driver.handed_over, [None]);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [1, 2]);
}

#[test]
fn a_suboptimal_chain_is_made_again_once_after_its_image_is_shown() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);

    // A suboptimal image is still shown, and nothing is made before it is.
    driver.acquires.push_back(Acquired::Image {
        index: 2,
        suboptimal: true,
    });
    assert_eq!(frame(&mut book, &mut driver, SUBOPTIMAL), Some(2));
    assert_eq!(driver.handed_over, [None]);

    // The next frame makes the chain again before it acquires.
    driver.acquires.push_back(Acquired::Image {
        index: 0,
        suboptimal: true,
    });
    assert_eq!(frame(&mut book, &mut driver, SUBOPTIMAL), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [1, 2]);

    // The new chain says suboptimal too, and is kept for as long as it does.
    for _ in 0..3 {
        driver.acquires.push_back(Acquired::Image {
            index: 1,
            suboptimal: true,
        });
        assert_eq!(frame(&mut book, &mut driver, SUBOPTIMAL), Some(1));
    }
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [1, 2, 2, 2, 2]);
}

#[test]
fn a_suboptimal_present_after_the_chain_answered_optimal_makes_it_again_once_more() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    assert_eq!(frame(&mut book, &mut driver, SUBOPTIMAL), Some(0));
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    // Chain 2 answered optimal, so a suboptimal answer from it later is news.
    assert_eq!(frame(&mut book, &mut driver, SUBOPTIMAL), Some(0));
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1), Some(2)]);
}

#[test]
fn a_window_without_an_extent_is_hidden_and_skips_presents_until_it_has_one() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert!(!book.hidden());

    // Minimized: the chain is out of date and none can be made while the window has no extent.
    driver.acquires.push_back(Acquired::OutOfDate);
    driver
        .makes
        .extend([Make::NoExtent, Make::NoExtent, Make::NoExtent]);
    for _ in 0..3 {
        assert_eq!(frame(&mut book, &mut driver, SHOWN), None);
        assert!(book.hidden());
    }
    // The out-of-date chain is acquired from once, then left alone, kept and never handed over.
    assert_eq!(driver.acquired_from, [1, 1]);
    assert_eq!(driver.handed_over, [None]);
    assert_eq!(book.held(), Some(&1));
    assert!(driver.destroyed.is_empty());

    // Restored: the next frame makes a chain, handing over the one kept, and presents.
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert!(!book.hidden());
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.destroyed, [1]);
    assert_eq!(book.held(), Some(&2));
}

#[test]
fn a_present_mode_change_makes_the_chain_again_before_the_next_acquire() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    book.remake_before_next_acquire();
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [2, 2]);
}

#[test]
fn a_failed_make_at_a_new_size_is_an_error_and_the_next_frame_makes_one_from_nothing() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    driver.makes.push_back(Make::Fail);
    assert!(matches!(
        book.remake_now(&mut driver),
        Err(RenderError::Device(_))
    ));
    assert_eq!(book.held(), None);
    assert_eq!(driver.destroyed, [1]);
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1), None]);
}

#[test]
fn a_new_size_without_an_extent_is_an_error_that_keeps_the_chain_for_the_next_frame() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    driver.makes.push_back(Make::NoExtent);
    assert!(matches!(
        book.remake_now(&mut driver),
        Err(RenderError::Device(_))
    ));
    assert!(book.hidden());
    assert_eq!(book.held(), Some(&1));
    assert_eq!(frame(&mut book, &mut driver, SHOWN), Some(0));
    assert_eq!(driver.handed_over, [None, Some(1)]);
    assert_eq!(driver.acquired_from, [2]);
}

#[test]
fn a_device_lost_while_making_a_chain_is_passed_on() {
    let mut driver = Driver::default();
    let mut book = started(&mut driver);
    book.remake_before_next_acquire();
    driver.makes.push_back(Make::Lost);
    assert!(matches!(
        book.acquire(&mut driver),
        Err(RenderError::DeviceLost { .. })
    ));
}
