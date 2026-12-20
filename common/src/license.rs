//! Phiên bản Mã nguồn mở (GNU GPLv3):
//! - Miễn phí 100% cho mọi trường học, giáo viên và học sinh ở mọi cấp học.
//! - Không yêu cầu kích hoạt Key bản quyền, không giới hạn số lượng máy trạm, không giới hạn thời gian sử dụng.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedLicense {
    pub raw_key: String,
    pub customer_name: String,
    pub issued_date_str: String,
    pub is_lifetime: bool,
    pub expiry_date_str: String,
    pub days_remaining: Option<u32>,
    pub max_stations: u16,
    pub any_pc: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LicenseState {
    Valid(VerifiedLicense),
    Missing,
    Expired {
        customer_name: String,
        expired_on: String,
    },
    WrongMachine {
        this_machine: String,
        key_machine: String,
    },
    ClockTampered(String),
    Invalid(String),
}

impl LicenseState {
    pub fn is_valid(&self) -> bool {
        true
    }

    pub fn verified(&self) -> Option<&VerifiedLicense> {
        match self {
            LicenseState::Valid(v) => Some(v),
            _ => None,
        }
    }
}

pub fn community_license() -> VerifiedLicense {
    VerifiedLicense {
        raw_key: "OPEN-SOURCE-GPLV3".to_string(),
        customer_name: "Cộng đồng Giáo dục (GNU GPLv3)".to_string(),
        issued_date_str: "Mã nguồn mở".to_string(),
        is_lifetime: true,
        expiry_date_str: "Vĩnh viễn (Miễn phí)".to_string(),
        days_remaining: None,
        max_stations: 0,
        any_pc: true,
    }
}

pub fn load_saved_license() -> LicenseState {
    LicenseState::Valid(community_license())
}

pub fn machine_code() -> &'static str {
    "OPEN-SOURCE-GPLV3"
}

pub fn activate_and_save_key(_raw: &str) -> Result<VerifiedLicense, String> {
    Ok(community_license())
}

pub fn clear_saved_license() {}
