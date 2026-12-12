# Pennywise 2.0 — future insights (owner's notes)

These are the owner's notes on what Pennywise 2.0 should become, saved as given
(2026-12-10). Images and tracking links are removed; the text is unchanged in
substance. How each item maps to data and to a phase is in
[../INSIGHTS.md](../INSIGHTS.md); the schema that supports it is in
[../DATA-MODEL.md](../DATA-MODEL.md).

> Note: statements about Indian tax law, the Income-tax Act 2025 and "Tax Year"
> terms come from these notes. They are **not verified**. Check them against an
> official source when the tax module is built. Tax rules live in versioned data
> files, never in code.

---

## Part A — Financial intelligence

What you have in Pennywise 2.0 is enough to build a fairly powerful personal
financial intelligence system, not just a monthly expense tracker.

Instead of simply showing charts of where your money went, Pennywise should help
you answer:

- How much money do I actually earn?
- How much can I safely spend every month?
- Where is my money leaking?
- How much am I saving, and is that improving?
- Can I afford a purchase, trip or investment?
- Am I financially prepared for emergencies?
- How much wealth can I accumulate over 1, 3, 5 or 10 years?

### 1. Monthly income intelligence

Distinguish actual income from transfers, refunds, borrowed money and reimbursements.

| Insight | What it tells you |
|---|---|
| Total monthly income | All genuine income received |
| Primary income | Salary or main income source |
| Secondary income | Freelance, business, interest, etc. |
| Income by source | How much each source contributes |
| Average monthly income | Average over 3, 6 and 12 months |
| Median monthly income | Your typical income, excluding unusually high months |
| Income growth | Month-on-month and year-on-year change |
| Income consistency | How predictable your income is |
| Income concentration | Percentage dependent on your primary source |
| Irregular income | Bonuses, incentives and occasional receipts |
| Actual available income | Income received after accounting for obligations and transfers |
| Income volatility | How much your monthly income fluctuates |

Particularly useful: calculate your **reliable monthly income** using recurring
income rather than treating a one-time bonus as permanent earning capacity.

### 2. Monthly spending intelligence

| Insight | What it tells you |
|---|---|
| Total monthly expenditure | Your actual spending |
| Fixed expenses | Rent, subscriptions, EMIs, etc. |
| Variable expenses | Food, shopping, travel, entertainment |
| Essential spending | Necessary living expenses |
| Discretionary spending | Optional lifestyle expenses |
| Category-wise spending | Where your money goes |
| Payee-wise spending | Which merchants receive your money |
| Daily average spending | Average daily expenditure |
| Weekend vs weekday spending | Behavioural spending patterns |
| Week-wise spending | Which weeks cost you the most |
| Cash vs digital spending | Payment-method distribution |
| Small transaction leakage | Frequent low-value purchases |
| Largest transactions | Biggest individual expenses |
| Spending frequency | How often you spend in each category |
| Spending growth | Which categories are becoming expensive |
| Refund-adjusted spending | Actual expenditure after refunds |

More advanced spending insights:

- **Lifestyle inflation:** is spending increasing whenever income increases?
- **Impulse spending:** unusual purchases and spending spikes.
- **Merchant dependency:** how much you spend at particular merchants.
- **Subscription leakage:** total recurring subscription costs per year.
- **Unused recurring commitments:** recurring charges that deserve review.
- **Expense seasonality:** months when spending is consistently higher.
- **Spending anomalies:** transactions much higher than your normal pattern.
- **Discretionary spending ratio:** percentage of income spent on non-essentials.
- **Cost of convenience:** delivery, cabs, convenience fees, etc.

### 3. Savings and wealth-building intelligence (high priority)

You should not just know how much you saved. You should know whether you are
progressing towards financial independence.

| Insight | What it tells you |
|---|---|
| Monthly savings | Income minus actual expenses |
| Savings rate | Percentage of income saved |
| Average savings rate | Average over 3, 6 and 12 months |
| Annual savings | Total savings in a financial year |
| Savings consistency | Number of months you saved money |
| Savings trend | Whether your savings are improving |
| Savings capacity | How much you could save if you reduced discretionary expenses |
| Unspent budget | Money remaining from monthly envelopes |
| Cash accumulation | Growth in your bank and cash balances |
| Savings distribution | How much is in savings accounts, wallets and other accounts |
| Emergency fund progress | Progress towards your emergency target |
| Financial goal progress | Progress towards individual savings goals |
| Savings efficiency | How much of your income remains after essential expenses |

Important calculations:

- Savings rate = (Income − Expenses) / Income × 100
- Essential expense ratio = Essential expenses / Income × 100
- Discretionary spending ratio = Discretionary expenses / Income × 100
- Monthly savings capacity = Income − Essential expenses − Debt obligations

The last one shows how much you could save before optional purchases.

### 4. Long-term financial planning

#### A. Emergency fund planning

| Insight | What it tells you |
|---|---|
| Monthly essential expenses | Minimum money needed to live |
| 3-month emergency target | Basic emergency fund |
| 6-month emergency target | More comfortable safety net |
| 12-month emergency target | Higher financial security |
| Current emergency savings | Eligible liquid savings |
| Emergency fund gap | How much more you need |
| Months of survival | How long current liquid funds can support you |
| Monthly emergency contribution | How much to save to reach the target |
| Estimated completion date | When you will reach your target |

Example calculator: essential expenses ₹15,000 × 6 months = target ₹90,000;
saved ₹30,000; gap ₹60,000; coverage 2.0 months; at ₹5,000 a month, 12 months to
target; 33.3% funded.

#### B. Savings goals and future purchases

Goals such as: new laptop, new phone, vehicle, vacation, house down payment,
education, wedding, emergency fund, long-term wealth.

For every goal: target amount; amount saved; remaining amount; required monthly
contribution; expected completion date; actual versus planned contribution;
whether it is on track; how much earlier it can be reached by reducing certain
expenses.

#### C. Future savings projections

Saving ₹5,000 a month, without returns: 1 year ₹60,000; 3 years ₹1,80,000;
5 years ₹3,00,000; 10 years ₹6,00,000; 15 years ₹9,00,000.

Hypothetical return scenarios (6%, 8%, 10% a year) can be shown. **Label them as
projections, not guaranteed returns.** Actual returns need investment data.

#### D. Financial independence indicators

Annual expense requirement; annual savings; annual savings rate; liquid assets;
total financial assets; total liabilities; net worth; net worth growth;
debt-to-income ratio; months of financial runway; estimated financial
independence target; estimated years to reach it.

A basic target: Annual expenses × 25. This is a rough 4%-withdrawal benchmark,
not a guaranteed safe target, especially with Indian inflation, taxes and
healthcare.

### 5. Credit card and debt intelligence

| Insight | What it tells you |
|---|---|
| Total outstanding | Current card liabilities |
| Total unbilled | Spending not yet on statements |
| Total unsettled | Transactions awaiting settlement |
| Total available credit | Remaining credit capacity |
| Credit utilisation | Used limit versus total limit |
| Card-wise utilisation | Which card is most heavily used |
| Monthly card spending | How much you charge to cards |
| Monthly card repayments | How much you repay |
| Upcoming bill obligations | Payments due in the next 7/15/30 days |
| Payment punctuality | Whether bills are paid on time |
| Minimum payment exposure | Amount due if only minimums are considered |
| Annual card spending | Total card usage |
| Refunds and credits | Money credited back |
| Card fee expenditure | Annual fees and other charges, if recorded |
| Card-wise spending distribution | Which card handles which categories |

Advanced: best card per category; cards near their limit; how much of next
month's income is already committed to card bills; card versus debit/UPI
spending; balances carried across cycles; money tied up in card payments; bills
paid too early or too late relative to cash flow; which cards are useful.

**Credit-card bill payments must never be counted as fresh expenses. The
underlying purchases are the expenses.**

### 6. Cash-flow and liquidity intelligence

A positive savings rate can still run out of cash if bills are due before salary.

| Insight | What it tells you |
|---|---|
| Opening cash position | Money at the start of the month |
| Closing cash position | Money at the end |
| Daily cash balance | How liquidity changes |
| Cash-flow surplus / deficit | Money left after outflows, or the shortfall |
| Lowest / highest balance day | When liquidity is tightest / loosest |
| Upcoming obligations | Expected payments |
| Expected income | Recurring income patterns |
| Projected closing balance | Expected month-end liquidity |
| Cash-flow volatility | How unpredictable your cash position is |
| Idle cash | Money sitting in accounts without a defined purpose |

Particularly valuable: a **30-day cash-flow forecast** from expected income,
subscriptions, EMIs, card bills, expected settlements and scheduled expenses,
showing whether a cash shortage may happen.

### 7. Split expenses and money owed

Total owed to you; total you owe; balance per person; average settlement time;
longest outstanding; partial settlement history; money recovered each month;
money paid on behalf of others; your share versus the bill total; unsettled
amounts by age; people with the highest balances; settlement success rate.

Outstanding recovery rate = Money recovered / Money owed × 100. Flag amounts
outstanding for more than 7, 15, 30 or 60 days.

### 8. Category and merchant intelligence

Categories: top 5; fastest-growing; decreasing; essential versus non-essential;
monthly average; versus previous month; versus the same month last year; actual
versus budget; consistently over budget; potential savings from cutting each by
10%, 20% or 30%.

Merchants: top 10 by spend; most frequent; average transaction; monthly trend;
increasing spend; annual spend; refunds and refund frequency; duplicate or
suspicious payment patterns.

**Spending leakage:** merchants or categories with frequent small amounts.
Example: food delivery 12× ₹2,400; coffee 10× ₹1,000; convenience 8× ₹800;
subscriptions 4× ₹1,200; total 34× ₹5,400 — cutting 25% frees ₹1,350 a month or
₹16,200 a year.

### 9. Budget intelligence

Budget versus actual; remaining budget; utilisation %; **daily safe-to-spend**
(= remaining flexible budget / days remaining); projected month-end spend;
categories likely to exceed; consistently under budget; adherence score;
performance over 3, 6, 12 months; recommended next-month budget from history;
potential savings from optimised budgets.

### 10. Recurring payments and subscriptions

Monthly and annual recurring total; active subscription count; cost per
subscription; renewal dates; monthly versus annual plan comparison; recurring as
% of income; price increases; failed recurring payments; duplicate
subscriptions; unusual recurring charges; trends. Show the **annual commitment**
(₹2,000 a month = ₹24,000 a year).

### 11. Refund, transfer and accuracy intelligence

Refunds per month; pending refunds; average refund time; refunds not matched to
the original; overdue expected refunds; unmatched bank transactions; possible
duplicates; missing statement entries; balance reconciliation gaps; unmatched
transfer pairs; transfer fees; cash withdrawals versus cash usage;
classification confidence; transactions awaiting review. A monthly **data
quality score** from unresolved items, reconciliation gaps and unreviewed rows.

### 12. Receipt and purchase intelligence (local AI extraction)

Average purchase value; item-wise spending; quantity per item; price history per
product; price increases; best-priced merchant per item; discounts; taxes paid;
delivery and convenience fees; effective discount %; cost per unit; spend by
brand and product type; monthly grocery basket cost; frequent items; unusual
price changes; duplicate purchases. Example price tracking: rice 1 kg ₹65 → ₹70
(+7.7%); milk 1 L ₹58 → ₹60 (+3.4%); eggs 12 ₹90 → ₹96 (+6.7%). This can become a
personal price-history database.

### 13. Trips and travel

Spend per trip; actual versus planned budget; transport, accommodation, food and
shopping; cost per travel day; average trip cost; most expensive trip; spend by
destination; travel as % of annual income; monthly saving needed for upcoming
trips; budget overruns; average annual travel spend (for a travel envelope).

### 14. Financial health score

A single personal progress score (example 85/100) with components: savings rate
and consistency 25%; emergency preparedness 20%; spending discipline 20%; debt
management 15%; budget adherence 10%; data completeness 10%. It is **not** a
creditworthiness or risk score, and it must use verified data and clearly
defined rules.

### 15. AI-powered financial intelligence

Pennywise should proactively find meaningful patterns instead of 20 charts.
Examples: food delivery up 32% versus the 3-month average (saving ~₹1,200 a month
if reduced); projected balance may fall below your minimum during the next card
cycle; laptop goal reachable 3 months early; shopping 45% above normal, three
transactions explain most of it; recurring commitments are 8% of income.

Also: unusual behaviour; lifestyle inflation; predicted month-end savings;
recommended budget; emergency fund completion; possible duplicate purchases;
recurring price changes; recommended savings targets; comparison with last
year; why savings decreased; top three saving opportunities; upcoming
obligations; unusually high merchant spend; cash-flow problems; a personalised
monthly report.

**Every AI recommendation shows the underlying numbers, the comparison period
and the reasoning. Recommendations must be explainable.**

### 16. Financial year and annual reports

Support the Indian April–March financial year: annual income, expenditure,
savings and savings rate; category-wise annual spend; income growth YoY; monthly
income versus expenses; net worth at start and end; card fees and interest;
taxes recorded in receipts; refunds; annual recurring commitments; goals
achieved; budget adherence; best and worst months; year-on-year comparison. Also
calendar-year and custom-period reports.

### 17. Priorities

Six sections:

1. Monthly overview — income, spend, savings, cash flow, net position. (P1)
2. Spending intelligence — categories, merchants, trends, leakage. (P1)
3. Savings and goals — emergency fund, savings rate, goals, projections. (P1)
4. Financial planning — bills, cash-flow forecast, recurring, affordability. (P1)
5. Debt and credit — utilisation, outstanding, repayments, obligations. (P2)
6. AI financial advisor — insights, anomalies, recommendations, forecasts. (P2)

### 18. Extra data that unlocks more

Salary/income classification; essential/discretionary category flag; goal
targets and deadlines; account purpose (salary, emergency, spending…); minimum
balance preference; loan interest rates; investment holdings and valuations;
investment contributions; tax and insurance information; expected income dates.

Limitation: bank balances alone do not give net worth if there are investments,
property or other assets; savings are not the same as cash left in accounts.

### 19. Top 20 to build first

1. Actual monthly income (excluding transfers, refunds and borrowed money)
2. Actual monthly expenses (after refunds and excluding others' shares)
3. Monthly savings and savings rate
4. Essential versus discretionary spend
5. Average monthly expenses over 3, 6 and 12 months
6. Monthly cash-flow forecast
7. Daily safe-to-spend
8. Emergency fund target and progress
9. Savings capacity and saving opportunities
10. 1, 3, 5 and 10-year savings projections
11. Upcoming card and loan obligations
12. Total outstanding debt and credit utilisation
13. Top categories and merchants
14. Lifestyle inflation detection
15. Recurring subscription spend
16. Monthly budget performance
17. Money owed to and by others
18. Net worth (where asset and liability data exists)
19. Monthly and annual financial health report
20. AI-generated, actionable recommendations

**Biggest recommendation:** answer three questions every month — Where did my
money go? (history) Where will my money go? (forecast) What should I do with my
money? (planning). Generate a monthly report: earned, spent, saved, what went
wrong, what improved, what to change next month.

---

## Part B — India-first

The core calculations are universal. India changes the financial calendar,
banking system, tax treatment, investment products, payment methods and
planning assumptions.

### 1. Financial calendar

- Financial year 1 April – 31 March; monthly reports by calendar month;
  FY reports April–March; tax-year reports aligned with the FY.
- (Unverified, see the note at the top) From 1 April 2026 the Income-tax Act,
  2025 uses "Tax Year" instead of "Previous Year / Assessment Year"; earlier
  income stays under the old framework.
- Support both FY and calendar-year reports; FY is the default.

### 2. Indian income sources

Salary (gross, net credited, growth); bonus; freelancing (per client);
business; bank interest; FD/RD interest; dividends; rental income; capital gains
(needs investment data); other (gifts, reimbursements, other receipts).

**A bank credit is not necessarily income:** salary is income; a transfer from
your own SBI account to HDFC is not; a friend returning borrowed money is not; a
reimbursement is classified separately; a card refund reduces spending and is
not income. Bank statements show net salary; gross salary and deductions need
payslips.

### 3. Payment system

UPI (QR, person-to-person, merchant, UPI Lite, UPI on credit cards); RuPay
debit and credit cards; IMPS, NEFT, RTGS and internal transfers; cash (ATM
withdrawals, cash spend, cash settlements). UPI can be funded by savings
accounts, prepaid wallets and eligible credit cards, so the **source account**
must be identified correctly.

Insights: UPI versus card versus debit spend; QR merchant versus personal UPI;
UPI frequency; cash withdrawn versus cash spent; gateway and convenience fees;
failed and reversed UPI payments; UPI-on-credit-card versus ordinary UPI.

**Never count a UPI payment made with a credit card as both a bank transfer and
a card expense.**

### 4. Savings and investments

EPF/VPF (employee and employer contributions, balance, interest, retirement
projection); PPF (contributions, balance, interest, maturity); NPS
(contributions, corpus, projection); mutual funds and SIPs (invested, current
value, returns, goal allocation); FD/RD (principal, maturity date, interest,
maturity value); gold (holdings, cost, value, realised gains). Also direct
stocks (including international), bonds and government securities, insurance
policies and premiums, home/vehicle/education/personal loans, property and other
major assets.

For mutual funds, use actual portfolio values and transactions; do not assume
every SIP debit is still invested.

### 5. Tax planner (separate module)

Estimated taxable income; gross versus take-home salary; TDS; TDS versus
estimated liability; tax paid; remaining liability; old versus new regime;
eligible deductions and exemptions; capital gains (Indian and foreign); deposit
interest; dividends; advance tax; tax-saving contributions; a tax-document
checklist.

Documents: Form 16 (salary and TDS); Form 26AS (tax credits); AIS or its
successor (reported information); payslips (gross and deductions); EPF
contributions; investment proofs; capital gains statements.

Support the rules for each year separately. **Never hardcode tax slabs or
deductions; make them configurable by tax year.**

### 6. Indian financial ratios (personal indicators, not lending ratios)

| Metric | Calculation |
|---|---|
| Take-home savings rate | Monthly savings / net salary |
| Fixed obligation ratio | Fixed obligations / net income |
| EMI burden ratio | Monthly EMIs / net income |
| Credit utilisation | Outstanding card balance / total limit |
| Emergency fund coverage | Liquid emergency savings / essential monthly expenses |
| Investment rate | Monthly investments / net income |
| Annual savings growth | Current FY savings versus previous FY |
| Debt-to-asset ratio | Total liabilities / total assets |
| Housing cost ratio | Housing expenses / net income |
| Recurring commitment ratio | Recurring obligations / net income |

### 7. India-first roadmap

1. UPI intelligence — payment source, merchant versus transfer, UPI patterns.
2. Indian tax planner — TDS, liability, salary components, regimes, records.
3. Indian retirement planner — EPF, VPF, PPF, NPS, corpus, inflation-adjusted
   future expenses.
4. Complete Indian net worth — bank accounts, deposits, investments, gold,
   property, loans and other liabilities.
5. Indian FY reporting — April–March, annual savings, tax-year comparisons,
   year-end summaries.

### 8. What existing data can and cannot give

Existing ledger data is enough for: income and spend, savings rate, spending
trends, emergency fund requirement, card intelligence, cash-flow forecast,
goals. It is **not** enough for: tax liability, complete net worth, retirement
corpus, investment returns, actual wealth growth — those need extra data.

**Never show estimates as verified financial facts.**

Final recommendation: keep the ledger as the foundation, and add an
India-specific intelligence layer that reads the ledger and optional
investment, salary and tax data, so the application does not need a redesign.
