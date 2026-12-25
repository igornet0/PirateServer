//! Digital ownership marketplace domain.
//! Core chain: Product → Edition → License → Order → Ownership → Resale → Royalty

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

/// Platform fee / royalty defaults in basis points (10000 = 100%).
pub const PRIMARY_FEE_BPS: i32 = 1000; // 10%
pub const SECONDARY_FEE_BPS: i32 = 500; // 5%
pub const DEFAULT_CREATOR_ROYALTY_BPS: i32 = 500; // 5%
pub const DOWNLOAD_URL_TTL_SECONDS: i32 = 300;

#[inline]
pub fn bps_amount(total: Decimal, bps: i32) -> Decimal {
    total * Decimal::from(bps) / Decimal::from(10_000)
}

/// Split a secondary-market sale: marketplace fee + creator royalty + seller.
pub fn split_secondary_sale(
    price: Decimal,
    marketplace_fee_bps: i32,
    creator_royalty_bps: i32,
) -> (Decimal, Decimal, Decimal) {
    let fee = bps_amount(price, marketplace_fee_bps);
    let royalty = bps_amount(price, creator_royalty_bps);
    let seller = price - fee - royalty;
    (fee, royalty, seller)
}

/// Split a primary sale: marketplace fee + creator proceeds.
pub fn split_primary_sale(price: Decimal, marketplace_fee_bps: i32) -> (Decimal, Decimal) {
    let fee = bps_amount(price, marketplace_fee_bps);
    (fee, price - fee)
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct MarketplaceSettings {
    pub id: i16,
    pub primary_fee_bps: i32,
    pub secondary_fee_bps: i32,
    pub default_creator_royalty_bps: i32,
    pub download_url_ttl_seconds: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductTag {
    pub product_id: Uuid,
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductFile {
    pub id: Uuid,
    pub product_id: Uuid,
    pub kind: String,
    /// Internal object key — never return to clients in list APIs.
    #[serde(skip_serializing)]
    pub storage_key: String,
    pub filename: String,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct Edition {
    pub id: Uuid,
    pub product_id: Uuid,
    pub name: String,
    /// unlimited | limited | one_of_one
    pub edition_type: String,
    pub max_supply: Option<i32>,
    pub sold_count: i32,
    pub primary_price: Decimal,
    pub currency: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Edition {
    pub fn remaining(&self) -> Option<i32> {
        self.max_supply.map(|max| (max - self.sold_count).max(0))
    }

    pub fn is_sold_out(&self) -> bool {
        matches!(self.remaining(), Some(0))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct LicenseTier {
    pub id: Uuid,
    pub edition_id: Uuid,
    /// personal | commercial | extended | exclusive
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub price: Decimal,
    pub currency: String,
    pub transferable: bool,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct Ownership {
    pub id: Uuid,
    pub product_id: Uuid,
    pub edition_id: Uuid,
    pub license_tier_id: Uuid,
    pub owner_id: Uuid,
    pub serial_number: Option<i32>,
    /// primary | secondary | gift | mint
    pub acquired_via: String,
    pub order_item_id: Option<Uuid>,
    /// active | listed | transferred | revoked
    pub status: String,
    pub transferable: bool,
    pub acquired_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ResaleListing {
    pub id: Uuid,
    pub ownership_id: Uuid,
    pub seller_id: Uuid,
    pub price: Decimal,
    pub currency: String,
    /// active | sold | cancelled
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub sold_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct LedgerEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub entry_type: String,
    pub amount: Decimal,
    pub currency: String,
    pub order_id: Option<Uuid>,
    pub ownership_id: Option<Uuid>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct Canvas {
    pub id: Uuid,
    pub product_id: Uuid,
    pub title: String,
    pub rows: i32,
    pub cols: i32,
    pub cell_price: Decimal,
    pub currency: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct CanvasCell {
    pub id: Uuid,
    pub canvas_id: Uuid,
    pub row_index: i32,
    pub col_index: i32,
    pub ownership_id: Option<Uuid>,
    #[serde(skip_serializing)]
    pub image_storage_key: Option<String>,
    pub image_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Public product detail enriched for marketplace UI.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MarketplaceProductDetail {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub product_type: String,
    pub status: String,
    pub version: String,
    pub creator_id: Option<Uuid>,
    pub creator_name: Option<String>,
    pub category_id: Uuid,
    pub category_name: String,
    pub rating: Decimal,
    pub review_count: i32,
    pub sales_count: i32,
    pub download_count: i32,
    pub view_count: i32,
    pub like_count: i32,
    pub secondary_royalty_bps: i32,
    pub transferable: bool,
    pub total_size_bytes: i64,
    pub featured: bool,
    pub trending: bool,
    pub is_new: bool,
    pub tags: Vec<String>,
    pub editions: Vec<EditionPublic>,
    pub images: Vec<crate::domain::ProductImage>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EditionPublic {
    pub id: Uuid,
    pub name: String,
    pub edition_type: String,
    pub max_supply: Option<i32>,
    pub sold_count: i32,
    pub remaining: Option<i32>,
    pub primary_price: Decimal,
    pub currency: String,
    pub is_active: bool,
    pub licenses: Vec<LicenseTierPublic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LicenseTierPublic {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub price: Decimal,
    pub currency: String,
    pub transferable: bool,
}

impl From<&LicenseTier> for LicenseTierPublic {
    fn from(lt: &LicenseTier) -> Self {
        Self {
            id: lt.id,
            code: lt.code.clone(),
            name: lt.name.clone(),
            description: lt.description.clone(),
            price: lt.price,
            currency: lt.currency.clone(),
            transferable: lt.transferable,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OwnershipPublic {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub edition_id: Uuid,
    pub license_tier_id: Uuid,
    pub license_code: String,
    pub serial_number: Option<i32>,
    pub max_supply: Option<i32>,
    pub status: String,
    pub transferable: bool,
    pub acquired_via: String,
    pub acquired_at: DateTime<Utc>,
    pub listed_price: Option<Decimal>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreatorDashboardStats {
    pub sales_total: Decimal,
    pub products_count: i64,
    pub orders_count: i64,
    pub downloads_count: i64,
    pub balance: Decimal,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SaleSplitPreview {
    pub price: Decimal,
    pub marketplace_fee: Decimal,
    pub creator_royalty: Decimal,
    pub seller_proceeds: Decimal,
    pub marketplace_fee_bps: i32,
    pub creator_royalty_bps: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn secondary_split_matches_spec() {
        let (fee, royalty, seller) = split_secondary_sale(d("40"), 500, 500);
        assert_eq!(fee, d("2"));
        assert_eq!(royalty, d("2"));
        assert_eq!(seller, d("36"));
    }

    #[test]
    fn primary_split_ten_percent() {
        let (fee, creator) = split_primary_sale(d("100"), 1000);
        assert_eq!(fee, d("10"));
        assert_eq!(creator, d("90"));
    }
}
