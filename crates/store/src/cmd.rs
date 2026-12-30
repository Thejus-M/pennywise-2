//! Typed commands: the one entry point for every write from the web app or the CLI.
//!
//! A client sends `{cmd_id, name, args}`. [`Command::parse`] turns `name` and `args`
//! into a [`Command`] (an unknown name or bad args is a client error and is not
//! recorded), then [`run`] executes it through the command bus.

use crate::bank;
use crate::bill;
use crate::bill_page;
use crate::card;
use crate::category;
use crate::command::{self, CmdError, CmdMeta, Outcome};
use crate::db::Db;
use crate::delivery;
use crate::envelope;
use crate::goal;
use crate::held;
use crate::ledger::{self as l};
use crate::lock;
use crate::payee;
use crate::person;
use crate::recurring;
use crate::refund;
use crate::rule;
use crate::settings;
use crate::split;
use crate::transfer;
use crate::trip;
use crate::vehicle;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
#[serde(tag = "name", content = "args", deny_unknown_fields)]
pub enum Command {
    #[serde(rename = "setting.set")]
    SettingSet { key: String, value: Value },
    #[serde(rename = "setting.remove")]
    SettingRemove { key: String },
    #[serde(rename = "undo")]
    Undo { target: String },
    #[serde(rename = "account.create")]
    AccountCreate(l::NewAccount),
    #[serde(rename = "account.update")]
    AccountUpdate(l::AccountUpdate),
    #[serde(rename = "account.archive")]
    AccountArchive(l::AccountArchive),
    #[serde(rename = "txn.create")]
    TxnCreate(l::NewTxn),
    #[serde(rename = "txn.update")]
    TxnUpdate(l::TxnUpdate),
    #[serde(rename = "txn.categorise")]
    TxnCategorise(l::TxnCategorise),
    #[serde(rename = "txn.note")]
    TxnNote(l::TxnNote),
    #[serde(rename = "txn.categorise_many")]
    TxnCategoriseMany(l::TxnMany),
    #[serde(rename = "guess.accept")]
    GuessAccept(crate::guess::Accept),
    #[serde(rename = "txn.review_many")]
    TxnReviewMany(l::TxnMany),
    #[serde(rename = "txn.review")]
    TxnReview(l::TxnReview),
    #[serde(rename = "txn.void")]
    TxnVoid(l::TxnId),
    #[serde(rename = "txn.restore")]
    TxnRestore(l::TxnId),
    #[serde(rename = "alloc.set")]
    AllocSet(l::AllocSet),
    #[serde(rename = "bank.add")]
    BankAdd(bank::NewConnector),
    #[serde(rename = "bank.remove")]
    BankRemove(bank::ConnectorId),
    #[serde(rename = "import.resolve")]
    ImportResolve(held::Resolve),
    #[serde(rename = "import.resolve_new")]
    ImportResolveNew(held::ObservationId),
    #[serde(rename = "transfer.scan")]
    TransferScan(transfer::Find),
    #[serde(rename = "bill.guess_scan")]
    BillGuessScan(transfer::Scan),
    #[serde(rename = "bill.drop_totals")]
    BillDropTotals(transfer::Scan),
    #[serde(rename = "bill.repair_items")]
    BillRepairItems(transfer::Scan),
    #[serde(rename = "bill.relink")]
    BillRelink(transfer::Scan),
    #[serde(rename = "transfer.card_scan")]
    TransferCardScan(transfer::Scan),
    #[serde(rename = "bill.link_scan")]
    BillLinkScan(transfer::Scan),
    #[serde(rename = "transfer.link")]
    TransferLink(transfer::Link),
    #[serde(rename = "transfer.confirm")]
    TransferConfirm(transfer::LinkId),
    #[serde(rename = "transfer.reject")]
    TransferReject(transfer::LinkId),
    #[serde(rename = "transfer.set_kind")]
    TransferSetKind(transfer::SetKind),
    #[serde(rename = "account.reconcile")]
    AccountReconcile(lock::Reconcile),
    #[serde(rename = "account.unlock")]
    AccountUnlock(lock::Unlock),
    #[serde(rename = "category.create")]
    CategoryCreate(category::Create),
    #[serde(rename = "category.update")]
    CategoryUpdate(category::Update),
    #[serde(rename = "category.archive")]
    CategoryArchive(category::Archive),
    #[serde(rename = "category.remove")]
    CategoryRemove(category::Remove),
    #[serde(rename = "card.statement_set")]
    CardStatementSet(card::StatementSet),
    #[serde(rename = "card.statement_remove")]
    CardStatementRemove(card::Id),
    #[serde(rename = "card.mark_paid")]
    CardMarkPaid(card::MarkPaid),
    #[serde(rename = "card.set_days")]
    CardSetDays(card::SetDays),
    #[serde(rename = "card.set_limit")]
    CardSetLimit(card::SetLimit),
    #[serde(rename = "card.accept_bank")]
    CardAcceptBank(card::AccountId),
    #[serde(rename = "goal.add")]
    GoalAdd(goal::Fields),
    #[serde(rename = "goal.update")]
    GoalUpdate(goal::Update),
    #[serde(rename = "goal.remove")]
    GoalRemove(goal::Id),
    #[serde(rename = "holding.add")]
    HoldingAdd(crate::wealth::Fields),
    #[serde(rename = "holding.update")]
    HoldingUpdate(crate::wealth::Update),
    #[serde(rename = "holding.remove")]
    HoldingRemove(crate::wealth::Id),
    #[serde(rename = "recurring.add")]
    RecurringAdd(recurring::Fields),
    #[serde(rename = "recurring.update")]
    RecurringUpdate(recurring::Update),
    #[serde(rename = "recurring.end")]
    RecurringEnd(recurring::End),
    #[serde(rename = "recurring.remove")]
    RecurringRemove(recurring::Id),
    #[serde(rename = "recurring.dismiss")]
    RecurringDismiss(recurring::Dismiss),
    #[serde(rename = "person.add")]
    PersonAdd(split::PersonAdd),
    #[serde(rename = "person.rename")]
    PersonRename(person::Rename),
    #[serde(rename = "person.merge")]
    PersonMerge(person::Merge),
    #[serde(rename = "person.name_add")]
    PersonNameAdd(person::Named),
    #[serde(rename = "person.name_remove")]
    PersonNameRemove(person::Named),
    #[serde(rename = "split.settle_many")]
    SplitSettleMany(person::SettleMany),
    #[serde(rename = "split.set")]
    SplitSet(split::SplitSet),
    #[serde(rename = "split.detail")]
    SplitDetail(split::SplitDetail),
    #[serde(rename = "split.remove")]
    SplitRemove(split::TxnRef),
    #[serde(rename = "split.settle")]
    SplitSettle(split::Settle),
    #[serde(rename = "split.unsettle")]
    SplitUnsettle(split::ShareRef),
    #[serde(rename = "bill.add")]
    BillAdd(bill::Add),
    #[serde(rename = "bill.read")]
    BillRead(bill::Read),
    #[serde(rename = "split.category")]
    SplitCategory(split::MyCategory),
    #[serde(rename = "bill.edit")]
    BillEdit(bill::Read),
    #[serde(rename = "bill.reading")]
    BillReading(bill::BillId),
    #[serde(rename = "bill.failed")]
    BillFailed(bill::Failed),
    #[serde(rename = "bill.categories")]
    BillCategories(bill::Categories),
    #[serde(rename = "bill.item_photos")]
    BillItemPhotos(bill::ItemPhotos),
    #[serde(rename = "bill.link")]
    BillLink(bill::Link),
    #[serde(rename = "bill.confirm")]
    BillConfirm(bill::BillId),
    #[serde(rename = "bill.assign")]
    BillAssign(split::BillAssign),
    #[serde(rename = "bill.kind")]
    BillKind(crate::bill_kind::SetKind),
    #[serde(rename = "bill.unlink")]
    BillUnlink(bill::BillId),
    #[serde(rename = "bill.drop_copies")]
    BillDropCopies(crate::bill_copy::Drop),
    #[serde(rename = "bill.remove")]
    BillRemove(bill::BillId),
    #[serde(rename = "bill.keep_one")]
    BillKeepOne(bill::KeepOne),
    #[serde(rename = "bill.file")]
    BillFile(bill::File),
    #[serde(rename = "bill.plan")]
    BillPlan(bill::Plan),
    #[serde(rename = "bill.join")]
    BillJoin(bill_page::Join),
    #[serde(rename = "bill.separate")]
    BillSeparate(bill::BillId),
    #[serde(rename = "bill.not_same")]
    BillNotSame(bill_page::NotSame),
    #[serde(rename = "delivery.set")]
    DeliverySet(delivery::Set),
    #[serde(rename = "payee.scan")]
    PayeeScan(payee::Scan),
    #[serde(rename = "payee.teach")]
    PayeeTeach(payee::Teach),
    #[serde(rename = "payee.set_category")]
    PayeeSetCategory(payee::SetCategory),
    #[serde(rename = "payee.rename")]
    PayeeRename(payee::Rename),
    #[serde(rename = "payee.merge")]
    PayeeMerge(payee::Merge),
    #[serde(rename = "refund.scan")]
    RefundScan(refund::Scan),
    #[serde(rename = "refund.fuel")]
    RefundFuel(refund::Scan),
    #[serde(rename = "refund.link")]
    RefundLink(refund::Link),
    #[serde(rename = "refund.confirm")]
    RefundConfirm(refund::LinkId),
    #[serde(rename = "refund.reject")]
    RefundReject(refund::LinkId),
    #[serde(rename = "refund.restore")]
    RefundRestore(refund::TxnId),
    #[serde(rename = "refund.expect")]
    RefundExpect(refund::Purchase),
    #[serde(rename = "envelope.set")]
    EnvelopeSet(envelope::Set),
    #[serde(rename = "envelope.remove")]
    EnvelopeRemove(envelope::Id),
    #[serde(rename = "envelope.assign")]
    EnvelopeAssign(envelope::Assign),
    #[serde(rename = "envelope.move")]
    EnvelopeMove(envelope::Move),
    #[serde(rename = "envelope.seed")]
    EnvelopeSeed(envelope::Seed),
    #[serde(rename = "trip.add")]
    TripAdd(trip::Fields),
    #[serde(rename = "trip.update")]
    TripUpdate(trip::Update),
    #[serde(rename = "trip.remove")]
    TripRemove(trip::Id),
    #[serde(rename = "trip.member")]
    TripMember(trip::Member),
    #[serde(rename = "trip.never")]
    TripNever(trip::Never),
    #[serde(rename = "vehicle.add")]
    VehicleAdd(vehicle::Fields),
    #[serde(rename = "vehicle.update")]
    VehicleUpdate(vehicle::Update),
    #[serde(rename = "vehicle.remove")]
    VehicleRemove(vehicle::Id),
    #[serde(rename = "vehicle.tag")]
    VehicleTag(vehicle::Tag),
    #[serde(rename = "vehicle.picture")]
    VehiclePicture(vehicle::Picture),
    #[serde(rename = "txn.not_duplicate")]
    TxnNotDuplicate(refund::TxnId),
    #[serde(rename = "rule.add")]
    RuleAdd(rule::Fields),
    #[serde(rename = "rule.update")]
    RuleUpdate(rule::Update),
    #[serde(rename = "rule.remove")]
    RuleRemove(rule::Id),
    #[serde(rename = "rule.enable")]
    RuleEnable(rule::Enable),
    #[serde(rename = "rule.move")]
    RuleMove(rule::Move),
    #[serde(rename = "txn.hide_duplicate")]
    TxnHideDuplicate(refund::HideCopy),
    #[serde(rename = "txn.merge_copies")]
    TxnMergeCopies(refund::MergeCopies),
}

/// Commands the web app may send. Payments and their accounts come from the
/// bank only (the user's choice): the rest stay for the store's own use and
/// its tests.
pub const CLIENT_COMMANDS: &[&str] = &[
    "rule.add",
    "rule.update",
    "rule.remove",
    "rule.enable",
    "rule.move",
    "setting.set",
    "setting.remove",
    "undo",
    "account.update",
    "account.archive",
    "txn.categorise",
    "txn.note",
    "txn.review",
    "txn.categorise_many",
    "txn.review_many",
    "guess.accept",
    "import.resolve",
    "import.resolve_new",
    "transfer.scan",
    "transfer.link",
    "transfer.confirm",
    "transfer.reject",
    "transfer.set_kind",
    "account.reconcile",
    "account.unlock",
    "category.create",
    "category.update",
    "category.archive",
    "category.remove",
    "card.statement_set",
    "card.statement_remove",
    "card.mark_paid",
    "card.accept_bank",
    "card.set_days",
    "card.set_limit",
    "envelope.set",
    "envelope.remove",
    "envelope.assign",
    "envelope.move",
    "envelope.seed",
    "bill.edit",
    "split.category",
    "trip.add",
    "trip.update",
    "trip.remove",
    "trip.member",
    "trip.never",
    "vehicle.add",
    "vehicle.update",
    "vehicle.remove",
    "vehicle.tag",
    "goal.add",
    "goal.update",
    "goal.remove",
    "holding.add",
    "holding.update",
    "holding.remove",
    "recurring.add",
    "recurring.update",
    "recurring.end",
    "recurring.remove",
    "recurring.dismiss",
    "person.add",
    "person.rename",
    "person.merge",
    "person.name_add",
    "person.name_remove",
    "split.settle_many",
    "split.set",
    "split.detail",
    "split.remove",
    "split.settle",
    "split.unsettle",
    "bill.link",
    "bill.confirm",
    "bill.assign",
    "bill.kind",
    "bill.unlink",
    "bill.remove",
    "bill.keep_one",
    "bill.file",
    "bill.plan",
    "bill.join",
    "bill.separate",
    "bill.not_same",
    "delivery.set",
    "payee.scan",
    "payee.teach",
    "payee.set_category",
    "payee.rename",
    "payee.merge",
    "refund.scan",
    "refund.fuel",
    "refund.link",
    "refund.confirm",
    "refund.reject",
    "refund.restore",
    "refund.expect",
    "txn.not_duplicate",
    "txn.hide_duplicate",
    "txn.merge_copies",
];

/// Commands an import (the enrich API) may send: they change details of a
/// payment that exists, or add what those details need. Never `txn.create`.
pub const ENRICH_COMMANDS: &[&str] = &[
    "trip.update",
    "envelope.set",
    "envelope.assign",
    "split.settle",
    "trip.add",
    "trip.member",
    "trip.never",
    "txn.categorise",
    "alloc.set",
    "txn.note",
    "category.create",
    "category.archive",
    "payee.rename",
    "person.add",
    "split.set",
    "split.detail",
    "split.remove",
    "bill.read",
    "bill.link",
    "bill.confirm",
];

impl Command {
    /// Parse an import's command: only [`ENRICH_COMMANDS`].
    pub fn parse_enrich(name: &str, args: &Value) -> Result<Command, String> {
        if !ENRICH_COMMANDS.contains(&name) {
            return Err(format!("{name} is not available to an import"));
        }
        Command::parse(name, args)
    }

    /// Parse a client command. The error text is for that client only: serde can
    /// quote the input, so callers must never log it.
    pub fn parse(name: &str, args: &Value) -> Result<Command, String> {
        serde_json::from_value(json!({ "name": name, "args": args })).map_err(|e| e.to_string())
    }

    /// Parse a command the web app sent: only [`CLIENT_COMMANDS`].
    pub fn parse_client(name: &str, args: &Value) -> Result<Command, String> {
        // A credit card can be added by hand: it holds no payments, only
        // its bills (payments still come only from the bank).
        if name == "account.create" {
            if args.get("kind").and_then(Value::as_str) != Some("credit_card") {
                return Err("account.create is not available: accounts come from your bank (except credit cards)".into());
            }
            return Command::parse(name, args);
        }
        if !CLIENT_COMMANDS.contains(&name) {
            return Err(format!(
                "{name} is not available: payments come from your bank"
            ));
        }
        Command::parse(name, args)
    }
}

/// Run a parsed command. `meta.name` and `meta.args` are what `command_log` stores.
pub fn run(db: &mut Db, meta: &CmdMeta, cmd: Command) -> Result<Outcome, CmdError> {
    match cmd {
        Command::SettingSet { key, value } => settings::set(db, meta, &key, &value),
        Command::SettingRemove { key } => settings::remove(db, meta, &key),
        Command::Undo { target } => command::undo(db, meta, &target),
        Command::AccountCreate(a) => command::execute(db, meta, |tx| l::account_create(tx, &a)),
        Command::AccountUpdate(a) => command::execute(db, meta, |tx| l::account_update(tx, &a)),
        Command::AccountArchive(a) => command::execute(db, meta, |tx| l::account_archive(tx, &a)),
        Command::TxnCreate(a) => command::execute(db, meta, |tx| l::txn_create(tx, &a)),
        Command::TxnUpdate(a) => command::execute(db, meta, |tx| l::txn_update(tx, &a)),
        Command::TxnCategorise(a) => command::execute(db, meta, |tx| l::txn_categorise(tx, &a)),
        Command::TxnNote(a) => command::execute(db, meta, |tx| l::txn_note(tx, &a)),
        Command::TxnCategoriseMany(a) => {
            command::execute(db, meta, |tx| l::txn_categorise_many(tx, &a))
        }
        Command::TxnReviewMany(a) => command::execute(db, meta, |tx| l::txn_review_many(tx, &a)),
        Command::GuessAccept(a) => command::execute(db, meta, |tx| crate::guess::accept(tx, &a)),
        Command::TxnReview(a) => command::execute(db, meta, |tx| l::txn_review(tx, &a)),
        Command::TxnVoid(a) => command::execute(db, meta, |tx| l::txn_void(tx, &a, true)),
        Command::TxnRestore(a) => command::execute(db, meta, |tx| l::txn_void(tx, &a, false)),
        Command::AllocSet(a) => command::execute(db, meta, |tx| l::alloc_set(tx, &a)),
        Command::BankAdd(a) => command::execute(db, meta, |tx| bank::connector_create(tx, &a)),
        Command::BankRemove(a) => command::execute(db, meta, |tx| bank::connector_remove(tx, &a)),
        Command::ImportResolve(a) => command::execute(db, meta, |tx| held::resolve(tx, &a)),
        Command::ImportResolveNew(a) => command::execute(db, meta, |tx| held::resolve_new(tx, &a)),
        Command::TransferScan(a) => command::execute(db, meta, |tx| transfer::find(tx, &a)),
        Command::BillGuessScan(_) => command::execute(db, meta, bill::guess_scan),
        Command::BillDropTotals(_) => command::execute(db, meta, bill::drop_totals),
        Command::BillRepairItems(_) => command::execute(db, meta, bill::repair_items),
        Command::BillRelink(_) => command::execute(db, meta, crate::bill_kind::relink),
        Command::TransferCardScan(_) => command::execute(db, meta, transfer::scan),
        Command::BillLinkScan(_) => command::execute(db, meta, crate::bill_kind::link_scan),
        Command::TransferLink(a) => command::execute(db, meta, |tx| transfer::link(tx, &a)),
        Command::TransferConfirm(a) => command::execute(db, meta, |tx| transfer::confirm(tx, &a)),
        Command::TransferReject(a) => command::execute(db, meta, |tx| transfer::reject(tx, &a)),
        Command::TransferSetKind(a) => command::execute(db, meta, |tx| transfer::set_kind(tx, &a)),
        Command::AccountReconcile(a) => command::execute(db, meta, |tx| lock::reconcile(tx, &a)),
        Command::AccountUnlock(a) => command::execute(db, meta, |tx| lock::unlock(tx, &a)),
        Command::CategoryCreate(a) => command::execute(db, meta, |tx| category::create(tx, &a)),
        Command::CategoryUpdate(a) => command::execute(db, meta, |tx| category::update(tx, &a)),
        Command::CategoryArchive(a) => command::execute(db, meta, |tx| category::archive(tx, &a)),
        Command::CategoryRemove(a) => command::execute(db, meta, |tx| category::remove(tx, &a)),
        Command::CardStatementSet(a) => {
            command::execute(db, meta, |tx| card::statement_set(tx, &a))
        }
        Command::CardStatementRemove(a) => {
            command::execute(db, meta, |tx| card::statement_remove(tx, &a))
        }
        Command::CardMarkPaid(a) => command::execute(db, meta, |tx| card::mark_paid(tx, &a)),
        Command::CardSetDays(a) => command::execute(db, meta, |tx| card::set_days(tx, &a)),
        Command::CardSetLimit(a) => command::execute(db, meta, |tx| card::set_limit(tx, &a)),
        Command::CardAcceptBank(a) => command::execute(db, meta, |tx| card::accept_bank(tx, &a)),
        Command::EnvelopeSet(a) => command::execute(db, meta, |tx| envelope::set(tx, &a)),
        Command::EnvelopeRemove(a) => command::execute(db, meta, |tx| envelope::remove(tx, &a)),
        Command::EnvelopeAssign(a) => command::execute(db, meta, |tx| envelope::assign(tx, &a)),
        Command::EnvelopeMove(a) => command::execute(db, meta, |tx| envelope::r#move(tx, &a)),
        Command::EnvelopeSeed(a) => command::execute(db, meta, |tx| envelope::seed(tx, &a)),
        Command::TripAdd(a) => command::execute(db, meta, |tx| trip::add(tx, &a)),
        Command::TripUpdate(a) => command::execute(db, meta, |tx| trip::update(tx, &a)),
        Command::TripRemove(a) => command::execute(db, meta, |tx| trip::remove(tx, &a)),
        Command::TripMember(a) => command::execute(db, meta, |tx| trip::member(tx, &a)),
        Command::TripNever(a) => command::execute(db, meta, |tx| trip::never(tx, &a)),
        Command::VehicleAdd(a) => command::execute(db, meta, |tx| vehicle::add(tx, &a)),
        Command::VehicleUpdate(a) => command::execute(db, meta, |tx| vehicle::update(tx, &a)),
        Command::VehicleRemove(a) => command::execute(db, meta, |tx| vehicle::remove(tx, &a)),
        Command::VehicleTag(a) => command::execute(db, meta, |tx| vehicle::tag(tx, &a)),
        Command::VehiclePicture(a) => command::execute(db, meta, |tx| vehicle::picture(tx, &a)),
        Command::RuleAdd(a) => command::execute(db, meta, |tx| rule::add(tx, &a)),
        Command::RuleUpdate(a) => command::execute(db, meta, |tx| rule::update(tx, &a)),
        Command::RuleRemove(a) => command::execute(db, meta, |tx| rule::remove(tx, &a)),
        Command::RuleEnable(a) => command::execute(db, meta, |tx| rule::enable(tx, &a)),
        Command::RuleMove(a) => command::execute(db, meta, |tx| rule::move_by(tx, &a)),
        Command::GoalAdd(a) => command::execute(db, meta, |tx| goal::add(tx, &a)),
        Command::GoalUpdate(a) => command::execute(db, meta, |tx| goal::update(tx, &a)),
        Command::GoalRemove(a) => command::execute(db, meta, |tx| goal::remove(tx, &a)),
        Command::HoldingAdd(a) => command::execute(db, meta, |tx| crate::wealth::add(tx, &a)),
        Command::HoldingUpdate(a) => command::execute(db, meta, |tx| crate::wealth::update(tx, &a)),
        Command::HoldingRemove(a) => command::execute(db, meta, |tx| crate::wealth::remove(tx, &a)),
        Command::RecurringAdd(a) => command::execute(db, meta, |tx| recurring::add(tx, &a)),
        Command::RecurringUpdate(a) => command::execute(db, meta, |tx| recurring::update(tx, &a)),
        Command::RecurringEnd(a) => command::execute(db, meta, |tx| recurring::end(tx, &a)),
        Command::RecurringRemove(a) => command::execute(db, meta, |tx| recurring::remove(tx, &a)),
        Command::RecurringDismiss(a) => command::execute(db, meta, |tx| recurring::dismiss(tx, &a)),
        Command::PersonAdd(a) => command::execute(db, meta, |tx| split::person_add(tx, &a)),
        Command::PersonRename(a) => command::execute(db, meta, |tx| person::rename(tx, &a)),
        Command::PersonMerge(a) => command::execute(db, meta, |tx| person::merge(tx, &a)),
        Command::PersonNameAdd(a) => command::execute(db, meta, |tx| person::name_add(tx, &a)),
        Command::PersonNameRemove(a) => {
            command::execute(db, meta, |tx| person::name_remove(tx, &a))
        }
        Command::SplitSettleMany(a) => command::execute(db, meta, |tx| person::settle_many(tx, &a)),
        Command::SplitDetail(a) => command::execute(db, meta, |tx| split::set_detail(tx, &a)),
        Command::SplitSet(a) => command::execute(db, meta, |tx| split::set(tx, &a)),
        Command::SplitRemove(a) => command::execute(db, meta, |tx| split::remove(tx, &a)),
        Command::SplitSettle(a) => command::execute(db, meta, |tx| split::settle(tx, &a)),
        Command::SplitUnsettle(a) => command::execute(db, meta, |tx| split::unsettle(tx, &a)),
        Command::BillAdd(a) => command::execute(db, meta, |tx| bill::add(tx, &a)),
        Command::BillRead(a) => command::execute(db, meta, |tx| bill::read(tx, &a)),
        Command::SplitCategory(a) => command::execute(db, meta, |tx| split::my_category(tx, &a)),
        Command::BillEdit(a) => command::execute(db, meta, |tx| bill::edit(tx, &a)),
        Command::BillReading(a) => command::execute(db, meta, |tx| bill::reading(tx, &a)),
        Command::BillFailed(a) => command::execute(db, meta, |tx| bill::failed(tx, &a)),
        Command::BillCategories(a) => command::execute(db, meta, |tx| bill::categories(tx, &a)),
        Command::BillItemPhotos(a) => command::execute(db, meta, |tx| bill::item_photos(tx, &a)),
        Command::BillLink(a) => command::execute(db, meta, |tx| bill::link(tx, &a)),
        Command::BillConfirm(a) => command::execute(db, meta, |tx| bill::confirm(tx, &a)),
        Command::BillAssign(a) => command::execute(db, meta, |tx| split::assign(tx, &a)),
        Command::BillKind(a) => command::execute(db, meta, |tx| crate::bill_kind::set(tx, &a)),
        Command::BillUnlink(a) => command::execute(db, meta, |tx| bill::unlink(tx, &a)),
        Command::BillDropCopies(a) => {
            command::execute(db, meta, |tx| crate::bill_copy::drop_copies(tx, &a))
        }
        Command::BillRemove(a) => command::execute(db, meta, |tx| bill::remove(tx, &a)),
        Command::BillKeepOne(a) => command::execute(db, meta, |tx| bill::keep_one(tx, &a)),
        Command::BillFile(a) => command::execute(db, meta, |tx| bill::file(tx, &a)),
        Command::BillPlan(a) => command::execute(db, meta, |tx| bill::plan(tx, &a)),
        Command::BillJoin(a) => command::execute(db, meta, |tx| bill_page::join(tx, &a)),
        Command::BillSeparate(a) => command::execute(db, meta, |tx| bill_page::separate(tx, &a)),
        Command::BillNotSame(a) => command::execute(db, meta, |tx| bill_page::not_same(tx, &a)),
        Command::DeliverySet(a) => command::execute(db, meta, |tx| delivery::set(tx, &a)),
        Command::PayeeScan(_) => command::execute(db, meta, payee::scan),
        Command::PayeeTeach(a) => command::execute(db, meta, |tx| payee::teach(tx, &a)),
        Command::PayeeSetCategory(a) => {
            command::execute(db, meta, |tx| payee::set_category(tx, &a))
        }
        Command::PayeeRename(a) => command::execute(db, meta, |tx| payee::rename(tx, &a)),
        Command::PayeeMerge(a) => command::execute(db, meta, |tx| payee::merge(tx, &a)),
        Command::RefundScan(_) => command::execute(db, meta, refund::scan),
        Command::RefundFuel(a) => command::execute(db, meta, |tx| refund::match_fuel(tx, &a)),
        Command::RefundLink(a) => command::execute(db, meta, |tx| refund::link(tx, &a)),
        Command::RefundConfirm(a) => command::execute(db, meta, |tx| refund::confirm(tx, &a)),
        Command::RefundReject(a) => command::execute(db, meta, |tx| refund::reject(tx, &a)),
        Command::RefundRestore(a) => command::execute(db, meta, |tx| refund::restore(tx, &a)),
        Command::RefundExpect(a) => command::execute(db, meta, |tx| refund::expect(tx, &a)),
        Command::TxnNotDuplicate(a) => {
            command::execute(db, meta, |tx| refund::not_duplicate(tx, &a))
        }
        Command::TxnMergeCopies(a) => command::execute(db, meta, |tx| refund::merge_copies(tx, &a)),
        Command::TxnHideDuplicate(a) => {
            command::execute(db, meta, |tx| refund::hide_duplicate(tx, &a))
        }
    }
}

#[cfg(test)]
mod client_tests {
    use super::*;

    /// A button whose command is not on the list only fails when it is pressed.
    #[test]
    fn the_web_app_sends_only_commands_that_are_allowed() {
        let web = include_str!("../../../web/src/lib/p2/writes.ts");
        let mut n = 0;
        for part in web.split("command").skip(1) {
            let Some(name) = part
                .strip_prefix("WithId('")
                .or_else(|| part.strip_prefix("('"))
                .and_then(|x| x.split('\'').next())
                .filter(|x| x.contains('.'))
            else {
                continue;
            };
            n += 1;
            assert!(
                CLIENT_COMMANDS.contains(&name) || name == "account.create",
                "{name} is not allowed"
            );
        }
        assert!(n > 30, "only {n} commands found in writes.ts");
    }

    #[test]
    fn only_a_credit_card_can_be_added_by_hand() {
        let card =
            json!({ "name": "SBI Card", "kind": "credit_card", "opening_date": "2026-11-01" });
        assert!(Command::parse_client("account.create", &card).is_ok());
        let savings = json!({ "name": "My bank", "kind": "savings", "opening_date": "2026-11-01" });
        assert!(Command::parse_client("account.create", &savings).is_err());
        assert!(Command::parse_client("txn.create", &json!({})).is_err());
    }
}
