use {super::*, proptest::prelude::*};

proptest! {
    #[test]
    fn a_child_exiting_with_any_code_but_zero_did_not_succeed(
        code in any::<i32>().prop_filter("zero is success", |code| *code != 0),
    ) {
        prop_assert!(!Exited::Code(code).succeeded());
    }

    #[test]
    fn a_code_without_its_high_bit_set_is_spelled_in_decimal(code in 0..=i32::MAX) {
        prop_assert_eq!(Exited::Code(code).spelling(), ExitSpelling::Decimal(code));
    }

    #[test]
    fn a_code_with_its_high_bit_set_is_spelled_in_hexadecimal_as_windows_documents_it(
        code in 0x8000_0000..=u32::MAX,
    ) {
        prop_assert_eq!(
            Exited::Code(code.cast_signed()).spelling(),
            ExitSpelling::Hexadecimal(code)
        );
    }
}

#[test]
fn a_child_exiting_zero_succeeded() {
    assert!(Exited::Code(0).succeeded());
}

#[test]
fn a_child_ending_without_a_code_did_not_succeed() {
    assert!(!Exited::WithoutCode.succeeded());
}

#[test]
fn the_highest_code_without_its_high_bit_set_is_spelled_in_decimal() {
    assert_eq!(
        Exited::Code(0x7FFF_FFFF).spelling(),
        ExitSpelling::Decimal(2_147_483_647)
    );
}

#[test]
fn the_lowest_code_with_its_high_bit_set_is_spelled_in_hexadecimal() {
    assert_eq!(
        Exited::Code(i32::MIN).spelling(),
        ExitSpelling::Hexadecimal(0x8000_0000)
    );
}

#[test]
fn a_child_ending_without_a_code_is_spelled_without_one() {
    assert_eq!(Exited::WithoutCode.spelling(), ExitSpelling::WithoutCode);
}
