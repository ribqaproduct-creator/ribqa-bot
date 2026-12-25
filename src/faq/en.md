# Frequently asked questions

This page walks through every sidebar menu in order: what it is for, what you see on screen and the questions people ask most. Every number in the screenshots is sample data; each picture carries a "Sample data" label. It is not your account or a trading record.

> For a full explanation of DCA and Grid, see the [Guide](#/guide). This page explains how the menus work.

## How the app is laid out {#layout}

![Dashboard: sidebar on the left, header on top, status bar at the bottom](shot:dashboard)

Every page uses the same layout:

- **Left sidebar:** the menus. Groups: Overview, Bots, Research, Portfolio, Control. At the bottom: **Settings**, **Account**, the theme button and the collapse button.
- **Left panel:** the page's filters or settings.
- **Center:** the page's main work: tables, forms, charts.
- **Right panel:** summaries and status. In a narrow window the right panel hides; the **Summary panel** button in the header opens it.
- **Header (top):** page title and buttons, the mode label (**Paper** or **Paper + Live**), the **Testnet exchange** badge when the testnet is in use, the **BTC 30 d** chip (see [BTC and its 50-day average](#/faq?s=market-trend)), the alerts bell, the exchange and ribqa.com connection chips, and your account.
- **Status bar (bottom):** exchange connections and the slowest latency, the ribqa.com connection, the BTC price, the vault (unlocked or locked), membership (**Not signed in** without an account) and the version number.

**Is the "Paper" label a button?** No, it only reports. It says **Paper** when every bot trades on paper and **Paper + Live** when at least one bot trades real money. Real money is switched on per bot.

**What do the dots on the connection chips mean?** A green dot means the connection works. Click a chip to check it again right away. "no key" on the exchange chip means there is no key for that exchange in the vault; paper bots do not need one.

**What is the number on the alerts bell?** Unread alerts: budget or position limits full, stop loss hit, trades closed, DCA/Grid cycles closed today, DCA/Grid cycles closed by a stop, a DCA/Grid bot that ended, vault auto-lock, server unreachable, the **Long hold** turning on. Choose which alerts you get under **Settings → Notifications**.

**What are the numbers and dots in the sidebar?** The number next to a bot menu is the count of running bots. The number next to **Positions & orders** counts open positions and open cycles. A dot next to **Risk & safety** means the daily stop tripped, or the **Long hold** is on, or has no reading while a TradingView or Pine bot runs; a **LIVE** chip there means at least one bot trades real money.

**What happens when I close the window?** The window hides and the app keeps running in the tray (the menu bar on macOS), so the bots keep trading. The first time, a notice says so. Click the tray icon or choose **Open ribqa bot** in its menu to bring the window back. To stop the app, choose **Quit** in the tray menu.

**What happens when I quit?** If bots are running, the app first lists the paper bots and the live bots that will stop. Stop-loss orders already on the exchange stay there, but nothing else manages those positions until you open the app again. On macOS, Cmd+Q shows the same warning. If a live entry has sent its order and is not booked yet, the quit waits up to 10 seconds for the booking. With no bot running the app quits at once.

**How do I change the theme or collapse the sidebar?** The theme button at the bottom of the sidebar cycles Light → Dark → High contrast → System. The arrow next to it collapses the sidebar; {{mod}}+B does the same.

**Why does the lock screen appear?** The vault (the encrypted store of your exchange keys) locks itself after a set time without activity: no mouse, keyboard or scroll input in the window. A vault that holds no key stays unlocked. Bots keep running while it is locked; the lock protects only the interface and the keys. Choose the duration under **Settings → Exchange keys → Auto-lock after**: from 5 min to 1 month. While real money holds an open position the vault does not lock itself.

**What happens if I open the app a second time?** Only one copy runs. Opening it again brings the open window to the front. The TESTNET build and the release build are separate apps and can run side by side.

## Dashboard {#dashboard}

The Dashboard shows on one screen what is running, what it made or lost and what needs attention. Nothing the app does not have is estimated; without data a field stays empty.

- **Left panel:** **Scope** (paper and live bots running), **Bots** (how many of each type run) and the **Long hold** card.
- **Center:**
  - **Getting started** checklist: a bot configured, a bot running. A DCA or Grid bot completes both steps. With no bot yet, it points to DCA Long Classic, a template that passed its test. Once all are done, **Hide checklist** removes it.
  - Summary tiles: **Open P&L now**, **Realized today**, **Net P&L, all time**, **Daily loss used**, **Capital in use**.
  - **Bot performance** table: every bot with its state, what it has open, **Open P&L** (what closing it all now would book), **Realized** (closed trades or cycles, after fees), **Total** (the two together: whether the bot is up or down) and its **Record**. Start and stop any bot from here.
  - **Open positions**: the open paper positions at their last price, worst first, with the **Stop → target** bar.
  - **Recent trades**: the last 10 closed trades.
- **Right panel:** **Alerts**, the **Daily stop** card and, when an exchange account is connected, the **Exchange account (real)** panel.

**Do the P&L tiles include DCA and Grid bots?** Yes. **Realized today** and **Net P&L, all time** add the closed DCA/Grid cycles, after fees and funding, deleted bots included. The note under each tile splits it: "TV/Pine x · DCA/Grid y". "TV/Pine" sums the TradingView, Pine and New trade positions, plus the results of any retired Futures, Spot or Pump bot; the **i** next to the tile name says the same. **Daily loss used** counts those trades only.

**What does "Daily loss used" measure?** Today's realized loss on closed trades as a share of the daily stop limit. The limit comes from the simulated balance and the daily stop % on the Risk & safety page. Unrealized losses of open positions do not count. DCA/Grid cycles do not count either: those bots are outside the daily stop.

## All bots {#all-bots}

![All bots: filters on the left, bots by type in the center](shot:bots)

Every bot of every type (TradingView, Pine, DCA, Grid) in one table.

- **Left panel (filters):** search (bot name or symbol), type, state, market (Spot/Futures), mode (Paper/LIVE), exchange and **Clear filters**. Filters are kept in the address.
- **Center:** four tiles for the bots on the page: **Running** (of how many), **Open P&L** (with the open positions and cycles), **Realized** (after fees, all time) and **Total**. Below them, one section per bot type, and **Signal bots** when the desk still has one. The DCA bots and Grid bots pages open with the same four tiles for their own bots.
- **Right panel:** **BTC and its 50-day average**, a summary per bot type and **Needs attention**: bots stopped by the daily stop, paused or ended DCA/Grid bots.

**What happened to the signal bots and the Signals page?** The signals were retired on 3 Nov 2026. The Signals page and the Signal bots page are gone, and no new signal bot can be made. A signal bot (Futures, Spot or Pump) saved before then still appears on All bots, in its own **Signal bots** section marked **Retired**, with its open positions. It never starts again. Its open positions stay managed until they close, and you can close them yourself on **Positions & orders** or on the bot's own page.

**What is on a retired signal bot's page?** Click its name. The page opens with its **Open P&L**, **Realized**, **Total** and **Record**, then its open positions, each with a **Close** button. A paper position closes at the live price. A real-money position gets a real market order on the exchange, so you are asked to type CLOSE. Tabs: **Overview**, **Trades** (closed trades and CSV), **Orders** (each open position's take profit and stop loss) and **Log**. A bot that was on real money keeps its **Mode** panel with **Switch to Paper**: **Close positions and switch** closes its real positions first, **Switch later** makes it Paper once they close.

**Can I still trade on signals?** Yes, on your own. The **TradingView bot** runs your TradingView alerts: indicator or strategy alerts reach the app through the ribqa.com relay and open, close or reverse one futures position per pair, within the limits you set. The **Pine bot** runs your own Pine-lite script on this computer. Both are created on **New bot**.

**Why can't I delete or edit a bot?** A bot with nothing open has **Delete** on its row and its page; one click removes it, and **Undo** stays on screen for 12 seconds. A bot with an open cycle or position shows **Stop and close position** instead. Settings are on the bot's own page: click the bot's name. Details in the [DCA bots](#/faq?s=dca-bots) section.

## BTC and its 50-day average {#market-trend}

The **BTC 30 d** chip in the top bar and the **BTC and its 50-day average** panel on All bots, DCA bots and Grid bots show BTC as numbers. They give no verdict on where the market goes. No bot reads them, except the long-grid option described below, and only when you turn it on.

- **The chip:** BTC's last daily close against the close 30 days before it, in %. Click it to open All bots.
- **The panel:** the last daily close, the **50-day average**, the **Distance to the average** (how far the close is above or below it) and the **Change, last 30 days**.
- **Source:** Binance spot daily BTC/USDT closes, read every 15 minutes.
- **On DCA and Grid bots:** a note says when the bot gains (market rising or falling), where BTC's last daily close sits against its 50-day average and, for an unchanged template, its test averages in months BTC rose and in months BTC fell. It becomes a warning while BTC is on the other side of the average from the bot. You see it on the templates, on the create forms and on every bot you can start; on a running bot only while it is a warning. It never blocks or delays Start. Without BTC data the note says so and Start works as usual.
- **The test averages:** December 2024 to October 2026, 11 months BTC rose and 12 it fell, by the last daily close of the month against the last one before it. Every month counts equally. A month's side is known only after it ends. Changed settings get no averages.
- **Long grids:** the form offers **Hold new cycles while BTC's daily close is below its 50-day average**. Open cycles continue. This option follows the average only after 2 daily closes in a row on the other side.

**Why don't the bots act on these numbers by themselves?** We tested exactly that on two years of data before building anything (8 Oct 2026, rules written before the run). For DCA, starting no new deals while BTC closed below its 50-day average cut the worst bot's drawdown by 5 to 7 points, and cut the return by about a third in the test period. For the signal bots, longs opened above the average and shorts opened below it lost less than the rest, but they still lost money in 2 of 3 periods. Neither result was strong enough to let the app trade on it. The app shows the numbers and you decide.

## DCA bots {#dca-bots}

![DCA bots list](shot:dca)

A DCA bot buys in steps as the price falls during a cycle (safety orders), lowering its average cost, and sells the whole position at the take profit. The full explanation is in the [Guide](#/guide?s=dca).

- **List:** name, symbol, market, state in words, budget, total P&L, realized, drawdown, cycles. Each row has the bot's controls: **Start** (a bot that never ran) or **Resume**, **Stop** while it runs (**Pause new entries** once a cycle is open), and **Stop and close position** when a cycle is open or **Delete** when nothing is. A Live bot not armed this session shows **Arm and start** or **Arm and resume**.
- **Header buttons:** **DCA templates**, **Export CSV** and **New DCA bot**.
- **Right panel:** the bots' summary and **Strategy budget and breaker**: declared balance, strategy budget cap, **Reserved by bots**, **Free under the cap**, max leverage and the portfolio breaker.

![A DCA bot's page: overview, open cycle and budget panel](shot:dca-detail)

Click a bot's name to open its page:

- **Tabs:** **Overview**, **Cycles**, **Orders**, **Fills**, **Settings**, **Log**. A bot on real money also gets **Real vs paper**.
- **Buttons:** at the top of the page, the same controls as the row: **Start** or **Resume**, **Stop** or **Pause new entries**, **Stop and close position** or **Delete**. The bot's state is written next to them, and the result of each click appears on the line below. **Clone** is in the page header.
- **Right panel:** the bot's state, the **Real money** panel and the strategy budget.

**What do the bot states mean?**

| State | Meaning |
|---|---|
| Waiting for entry | Running, no open cycle; waiting for its start condition |
| In cycle | Running with an open cycle |
| Paused: managing open cycle | No new cycles; the open cycle is managed until its take profit or stop |
| Paused: Price feed older than 3 minutes | No new price for 3 minutes; resumes by itself when prices return |
| Paused after stop-loss | A stop closed the last cycle; no new cycle opens until you press **Resume** |
| Stopped | Opens no new cycles and holds no cycle |
| Ended | Finished for good after a liquidation or losses; **Clone** sets it up again |

**What is the difference between Pause new entries, Stop and close position, and Delete?**

- **Pause new entries:** no new cycles. With no cycle open the button reads **Stop**. An open cycle keeps being managed until its take profit or stop.
- **Stop and close position:** the open cycle closes at market right away (fees and slippage included) and the bot stops. One click; the line under the buttons shows where it closed and the net result. On a Live bot the real position on the exchange is closed and its stop cancelled.
- **Delete:** one click removes the bot from the desk, with **Undo** for 12 seconds before anything is sent. Its cycles and fills stay in the CSV export. A Live bot shows **Back to paper and delete** instead.

**Why can't I delete or edit my bot?** **Delete** appears only when the bot has nothing open; with an open cycle the same place shows **Stop and close position**. While a cycle is open, only name, start, restart and protection settings can change; symbol, budget, leverage and strategy settings are locked. To change them now, use **Stop and close position**, edit, then **Start**. A bot on real money cannot be edited until it is back on paper; **Back to paper and delete** does both in one click once its real position is closed.

**What happens after a stop loss?** Every stop exit pauses the bot: the leverage stop, your own stop loss on a DCA bot, and **Stop beyond range** on a grid. The state reads "Paused after stop-loss" and the bot page names the cycle that stopped, the price, the time and the net result. No new cycle opens until you press **Resume** on that line or with the controls; nothing restarts by itself. A Live bot not armed this session shows **Arm and resume** and asks for LIVE first. The same happens when the exchange stop closes a real position.

**What does "Paused: Price feed older than 3 minutes" mean?** The bot has had no new price for 3 minutes and waits rather than trade on an old one. It is usually a short outage of the exchange or the internet connection. When prices return the bot resumes by itself and processes the missed minutes in order; pressing **Resume** does not fix it. Closing the cycle is not possible either until a price arrives, because the app never books a close at an old price. A new bot does not help: it uses the same price source.

**What happens to my bots when I restart the app?** Paper bots that were running resume by themselves, oldest first, but only if they pass the Start checks again: leverage within the risk level's maximum, valid settings, the budget cap and the balance. A bot that fails a check stays stopped, and its page says why ("Not resumed after the restart"). A bot whose open cycle cannot be read stays stopped too. A bot on real money comes back stopped and waits for you. Open cycles are not lost: the closed time is processed and the cycle keeps being managed. A forced close that found no price before the restart is kept and tried again.

**What is the budget cap? I get "Over the DCA/Grid budget cap".** The budgets of all DCA and Grid bots together cannot exceed a share of the simulated balance set by the risk level:

| Risk level | Cautious | Calm | Balanced | Ambitious | Greedy |
|---|---|---|---|---|---|
| Total DCA/Grid budget | 20% | 30% | 40% | 60% | 80% |

Example: on a fresh install (1000 USDT simulated balance, Cautious), all DCA/Grid bots together may reserve at most 200 USDT. The error shows what is free and the cap. To raise it, increase **Simulated balance (USDT)** or the risk level on Risk & safety. Stopped bots with no cycle reserve nothing.

**What is the minimum budget?** The smallest budget at which every order of the bot is at least the pair's smallest accepted order: 5 USDT on most pairs, more on some (BTCUSDT futures takes about 0.002 BTC, about 93 USDT at today's price). The Budget field and the **Summary** panel show it as **Minimum budget**. A new bot opens with a budget the app accepts: the template's budget if it fits under the cap, otherwise at least the minimum rounded up to a clean figure. When no budget under the cap clears the minimum, the form keeps the budget and uses fewer safety orders (DCA) or grid intervals, says so next to the field (for example "Adjusted to fit 200 USDT: 1 safety orders instead of 4") and offers **Revert**. On a DCA bot the stop has already removed the safety orders past it ("8 safety orders → 4"), so the count starts from the orders that are left. A budget you type is never raised. If even the fewest orders do not fit, the field states the true minimum and links to Risk level.

**"Another bot already runs this pair, market and side"?** Only one bot may run on the same pair, market and side at a time; otherwise their orders would mix. Pause the other bot or choose another pair.

**Why can't I raise the leverage?** Leverage is capped by the risk level: Cautious 2x, Calm 3x, Balanced 5x, Ambitious 10x, Greedy 20x. Spot is always 1x. If you lower the level below a bot's leverage, that bot holds new cycles ("Leverage above your risk level's maximum").

**How do I switch a DCA bot to real money?** Only in a build with real money, and only for Binance Futures bots. In the bot's **Real money** panel, the three items under **Before real money** must pass: a verified Binance trade key, a stop (the leverage stop, your own stop loss or a drawdown stop) and no open paper cycle. Then press **Switch to real money** and type LIVE. The first 3 cycles run as a pilot at a small size (a position of about 100 USDT); **End pilot** switches to full size. Real money stays on after the app restarts. While the bot is on real money or holds real positions, its exchange cannot change.

**What does the "Real vs paper" tab show?** Every real fill next to the simulation's fill at the same moment: the price difference (slippage), its USDT cost and the delay. Positive slippage is a cost.

## Grid bots {#grid-bots}

![Grid bots list](shot:grid)

A grid bot places evenly spaced buy and sell orders across a price range and collects small profits as the price moves back and forth inside it. The full explanation is in the [Guide](#/guide?s=grid).

![A grid bot's page](shot:grid-detail)

The list, the bot page, the buttons, the states, the budget cap and the delete rules are the same as for DCA bots; the [DCA bots](#/faq?s=dca-bots) section applies to Grid too. Grid-specific:

**What does "Paused: Price outside the grid range" mean?** The price left the bot's trading range. Grid orders work inside the range, so the bot waits and resumes when the price comes back.

**Why are there no fills at all?** A fill needs the price to move by the distance between grid levels. In a quiet market hours without a fill are normal. The **Orders** tab on the bot's page shows the waiting buy and sell levels.

**Which grid templates passed the tests?** None. Only two DCA templates passed: DCA Long Classic and DCA Long Wide. Grid templates are there to learn and try; try them in a [Backtest](#/faq?s=backtest) first.

## New bot {#new-bot}

![New bot: the bot types](shot:bot-new)

The page where you choose a bot type. Four cards: **DCA bot**, **Grid bot**, **TradingView bot** and **Pine bot**. Each card says how that type trades, what it **Suits**, **Your bots** of that type (how many, how many running) and, for DCA and Grid, how many of its **Templates** passed their checks. DCA and Grid cards have **From a template** and **Blank**; the TradingView and Pine cards open their own pages. The **Paper and real money** panel above the cards says how a bot moves from paper to real money. The N key opens this page too.

![The DCA bot form](shot:dca-new)

The DCA or Grid form:

- **Bot:** name, market, direction (DCA) or grid mode, pair, **Budget**, **Leverage** and **Margin mode** (always isolated).
- **Orders and exits** (DCA) or **Grid** settings.
- Start and restart settings.
- **Protection:** **Bot drawdown stop**, **Hold new cycles while the long hold is on**, on long grids **Hold new cycles while BTC's daily close is below its 50-day average**, the portfolio breaker.

The **Summary** panel on the right shows the minimum budget, whether the budget fits under the cap, the order ladder, the estimated liquidation and the worst case. For the meaning of each setting, use the "What does each setting do?" link above the form.

A blank **New DCA bot** form starts from the DCA Long Classic ladder, with the drawdown stop, the long hold option and the portfolio breaker on. A note above it names the templates that passed their checks; a blank grid form says 0 of 4 grid templates passed.

**What is the difference between Create and Create and start?** **Create and start** is the main button: it saves and starts the bot in one click; its budget must fit in what is free under the cap now. **Create** saves the bot and leaves it stopped. If the start is refused, the bot is still created and its page shows the reason.

**Why does the app ask me to confirm "Liquidation possible, no stop"?** The summary shows a liquidation price and nothing closes the position before it: the leverage stop is set to 0 and the stop loss (DCA) or **Stop beyond range** (grid) is off. That includes a short DCA at 1x: a 1x short is liquidated when price roughly doubles.

**Where does the stop sit?** Every DCA and Grid bot gets a stop from its leverage. **Largest loss on margin at the stop** is 20% by default, and the stop sits that share divided by the leverage from the average entry: 10% below it for a 2x long, 4% at 5x (above it for a short). It never sits past 80% of the distance to liquidation; when that cap sets the stop, the form says so. The form shows the line, for example "Stop: 10% below the average entry · at most 20% of margin at 2× leverage". Safety orders the stop would reach first are dropped from the deep end, and the form says how many are left ("8 safety orders → 4"). If no safety order is left, the form says the bot buys once. On a grid, buy levels below a long stop (sell levels above a short stop) get no order, and a grid whose stop would leave a side with no order at all is refused. A bot saved without any stop shows "No stop-loss set" on its page, with **Use this stop**. Switching on your own **Stop loss from average entry** (DCA) replaces this stop. Setting the margin loss to 0 turns the leverage stop off. A stop exit pauses the bot (see [DCA bots](#/faq?s=dca-bots)).

**Why is my stop loss refused?** A DCA stop loss must sit beyond the last safety order and before the liquidation price of every order in the ladder; a stop past liquidation would never fire. When you switch the stop loss on, the form proposes a value that fits.

## Templates {#presets}

![Presets list](shot:presets)

DCA and Grid templates tested on past prices. Each has its test results and a verdict. Every figure is per bot per month: a new 1000 USDT bot per pair each month, with a cycle still open at month end left to run on until it closes. It is not one bot kept running for months.

- **Passed checks:** all four checks passed: profit in every data period, the test interval above zero, every test month positive, no liquidation.
- **Under review:** passed all four checks on the original test window, but a later re-run with a partial month did not confirm every check. The template stays, with that month shown, until the dated re-read.
- **Did not pass:** at least one check failed; the failed one is named.

The page opens with the count of each verdict for the type shown, the date of the next re-read and the day count of the running simulation.

![A preset's results page](shot:preset)

Click a template to see its settings, results per data window and the test method. **Start on paper** creates a Paper bot from it and starts it in one click; a line above the list names the bot and its budget, with a link to it and **Undo**. **Customize** opens the form with the template instead; **Backtest** opens it on the Backtest page.

**Can I use a template that says "Did not pass"?** Yes, on paper. **Start on paper** starts it like any other, and the line under the list says that it did not pass its historical checks. Try it in a backtest first.

**What if I change a template's settings?** Name and budget are free. If you change any other setting, the template's results no longer describe your bot; the form says so and the bot is saved without the template link. The pair matters too. The banner names the pairs the template was tested on. BTC-only templates need BTCUSDT; on any other pair the link is dropped. For templates tested on a ranked list (for example the top 5 by volume, or the altcoin template's pairs ranked 6 to 15), the banner says your pair is not checked against that list.

**What is the "Simulated since 8 Oct" column?** Since 8 Oct 2026 the server runs every template forward, every 6 hours, with the same simulator and settings as their test: a new 1000 USDT bot per pair each month, 1x, the month's coin list, fees, slippage and funding included, open cycles valued at the last close. Nobody's money is in them; they show how each template does after its test ended. The column is the total return since the start, not per month; the test column is per bot per month. For the first 30 days the column shows the day count (for example **3/30 d**) and nothing is ranked: a few weeks mostly show what the market did. The template's own page shows the numbers from day one, with that note.

**What does "Tested with the previous stop rule" mean?** The template results were produced with each template's old stop. Since 0.4.0 every DCA and Grid template uses the leverage stop, and a bot pauses after a stop-loss. The label sits next to every figure from those tests: on this page, on New bot, in the bot form and on Before you trade. The averages for months BTC rose and fell carry no label, because they come from a newer run with the current stop.

**Do these results show future profit?** No. They are a simulation on past prices with the costs shown; not a trading record and not a forecast.

## Backtest {#backtest}

![Backtest: run settings on the left, past runs in the center](shot:backtest)

Try a DCA or Grid setup on past prices. It is the safest way to test before real money.

- **Left panel (Run settings):** bot type, **Interval** (15m, 1h, 4h, 1d), **Window** (30 days to 2 years, or custom dates; at most 3 years) and all the bot's settings.
- **Run backtest** starts it; candle download progress is shown meanwhile. One run at a time.
- **Runs:** the last 50 runs, kept on this computer. Each row shows the net result, max drawdown, cycles and data coverage.

![A backtest report](shot:backtest-report)

The report shows net P&L, closed cycles, max drawdown, fees, the deepest safety order, liquidations, the equity chart and the cycles table. **Edit and rerun** opens the form with the same settings.

**Why do I need to sign in to backtest?** Historical candles come from the ribqa.com server with your session.

**The report's "coverage" is low. Is that a problem?** Coverage is the share of requested candles received. Below 95% a warning appears; a result on missing data is less reliable.

**Does a backtest show exactly what the bot would do?** No. Fees are included, but futures funding, the long hold and risk gates are not simulated. The report labels this. The drawdown is read at the closes of the chosen candle interval, while paper bots use 1-minute candles; a longer interval shows less of the drawdown.

## Guide {#guide}

![The Guide page](shot:guide)

The in-app handbook for DCA and Grid bots: how they work, worked examples, every setting, risk math, backtesting, real money and a glossary. The **Contents** list on the left moves between sections; the "What does each setting do?" links in forms take you to the matching section. The guide is in English, Turkish and German; other languages open the English text.

## Positions & orders {#positions}

![Positions & orders: Paper tab](shot:positions)

Everything that is open. Paper and real money are on separate tabs and never mix.

- **Paper tab:** the open positions of TradingView, Pine and retired signal bots, with the last **Price** and **P&L now**, and DCA/Grid bots' open cycles. Filters on the left (symbol, bot, direction); on the right the totals, open P&L of positions and cycles, and exposure of the declared balance.

**What is "P&L now"?** What closing the position at the last price would book: fees included, in USDT and as % of the position's capital, the same calculation as the closed trade. The engine reads the price every 4 seconds while a position is open; a position it has not priced yet shows **Waiting for price**, never an estimate. The **Stop → target** bar shows where the price sits between the stop (left) and the target (right); the tick is the entry.
- **Exchange tab:** the real positions on each exchange whose key is in the vault.

![Exchange tab: real positions on the Binance account](shot:positions-exchange)

**Does the Close button send a real order?**

- **On the Paper tab:** no. The position is booked at the live price. **Close all** closes every paper position and DCA/Grid cycle and asks you to type CLOSE. If a DCA/Grid bot is on real money, its Binance position is closed too; the dialog says so.
- **On the Exchange tab:** yes. Every **Close** and **Close all** sends a real reduce-only market order to the exchange that holds the position and asks you to type CLOSE. It works on every order venue whose key the vault accepts (Exchange keys shows the list). It is the one manual write the app allows in every build.

**When does a close count as done?** Only when the account reads flat on that symbol. If a remainder is left, the app sends one more reduce order; the stop is not cancelled and nothing is booked until the account is flat. **Close all** tries every position, even after one fails, and then lists the positions still open.

**Why are the buttons on the Exchange tab grey?** When the account snapshot is older than 60 seconds, the close buttons wait for a fresh one; no real order goes out on stale data.

**What does a "No exchange stop" chip mean?** The exchange did not confirm a protective stop for a real position. The app works to protect it; when you see this chip, check the position on the exchange as well.

## History & stats {#history}

![History & stats](shot:history)

Closed trades and performance stats.

- **Left panel (filters):** symbol, range (today, 7, 30 or 90 days), bot, direction and exit reason.
- **Center:**
  - Totals: **Net P&L**, win rate, **Profit factor**, **Max drawdown**, trades, **Average trade**, **Best trade** and **Worst trade**.
  - **Net P&L over time**: the running total after each closed trade, and below it the net of each UTC day (gains up, losses down).
  - **By bot**, **By exit reason** and **By symbol**: trades, record (closed at the target / at the stop), net and average result for each.
  - The trade table, then the **DCA/Grid cycles** section with the closed cycles, after fees and funding, deleted bots included.
- **Right panel:** **Selection** (trades shown, period, long / short, gains / losses) and **Streaks** (the current run and the longest runs of gains and of losses).
- **Export CSV** in the header writes the trades to a file; **Export old signal skips (before 0.4.0)** writes the skip log the signal bots kept until the signals were retired.

**Do the figures follow the filters?** Yes. Every figure on the page, the totals, chart and breakdowns included, is worked out over the trades the filters leave, with the same rules as the totals elsewhere in the app. The totals at the top cover closed trades; the DCA/Grid cycles have their own totals in their section, and the Dashboard adds the two.

**Are real and Paper trades counted together?** No. **Statistics scope** switches between **Paper** and **Real money** (**Testnet** in the testnet build); the two are never added together.

## Risk & safety {#risk}

![Risk & safety: risk at a glance, the sections and the risk level](shot:risk)

Every limit and safety control in one place. Changes apply at once. The **Sections** list on the left jumps to each part and shows its state.

- **At risk now** (top): **If every stop hits** (what all open positions would book at their current stops, fees included), **Left before the daily stop** (with whether every stop hitting would trip it), **Capital in use**, **DCA/Grid budget used** and **Left before the breaker**.
- **Open risk**: every open position with its current stop (**At entry** once the breakeven move has armed), how far the price is from it, and what it would book there. Largest loss first.
- Then the risk level and its limits, the daily stop, the **Long hold**, the LIVE gate, emergency controls and the DCA/Grid budget and breaker. On the right: exposure per bot and phone remote control.

**How is "Left before the daily stop" worked out?** The daily stop trips when today's realized NET result reaches the limit (a share of the simulated balance). A gain made today adds to the room; a loss uses it up. Unrealized losses do not count until a position closes.

**What do the risk levels change?**

| Level | Max leverage | Max positions (per TradingView or Pine bot) | Capital per position | Daily stop | DCA/Grid budget |
|---|---|---|---|---|---|
| Cautious | 2x | 3 | 2% | 2% | 20% |
| Calm | 3x | 5 | 4% | 4% | 30% |
| Balanced | 5x | 8 | 6% | 6% | 40% |
| Ambitious | 10x | 12 | 10% | 10% | 60% |
| Greedy | 20x | 20 | 15% | 15% | 80% |

Every percentage is of the **Simulated balance (USDT)**. Picking Greedy shows a warning and asks for **I understand the risk**.

**Can I set my own daily loss limit?** Yes, but only a stricter one. If you type a looser value than the level's cap, the level's cap stays in force.

**What does the live readiness check do?** It reads everything real money needs in one pass: Binance endpoint, trade-only key, your clock against Binance, futures balance, one-way position mode, positions no bot holds, daily stop, **Long hold**, membership and live bots. Each row is marked **OK**, **Check** or **Blocks**; a row with a problem has a **Fix** link to where it is fixed. It only reads; no order is sent. **Check now** runs it again.

**What is the Long hold?** A gate that ribqa.com sets. It has three states. **Off**: no entry is held. **On**: new long entries wait; shorts continue. **No reading**: entries that need this reading are refused. A DCA or Grid bot follows it only when **Hold new cycles while the long hold is on** is ticked in its form; open cycles continue either way. The status shows on the Dashboard, here on Risk & safety and as a dot next to **Risk & safety** in the sidebar.

**What do I do in an emergency?** In the **Emergency** section:

- **Stop all bots:** the same as **Stop** on every running TradingView and Pine bot. No new entries; open positions stay managed.
- **Pause all DCA and Grid bots**.
- **Close all DCA and Grid cycles** (type CLOSE).

To close real positions on an exchange use **Positions & orders → Exchange**.

## Settings {#settings}

![Settings: General tab](shot:settings-page)

The sections are listed on the left, each with its current state (language and theme, alerts shown, phone, number of keys, version). The right panel shows this installation at a glance: version, update state, build, where Binance orders go, the vault, keys, the phone and alerts shown, plus links to help.

- **General:** **Language** (with number, amount, date and time zone previews), **Theme** (Light, Dark, High contrast, System, each with a preview) and **Keyboard shortcuts**. For example: {{mod}}+1…9 opens the menus, N opens a new bot, {{mod}}+B collapses the sidebar.
- **Notifications:** which **In-app alerts** the bell shows, grouped into Safety, Bots and trades, and Market and connection. Each row says when the alert fires and how many are active now. Hiding one hides the notice only; the bots still act on it.
- **Devices:** pairing for phone remote control, what a paired phone can and cannot do, and how pairing is protected.
- **Exchange keys:** your API keys, which key to add, connection tests, the vault and its password.
- **About:** version and build, updates, installation details (system, WebView2, endpoints, data folder) with **Copy diagnostics** for support, where your data goes, the licence and source, and contact. **Copy diagnostics** leaves out the data folder path and the desk id.

![Exchange keys tab: stored keys and the vault](shot:accounts)

**Which Binance key should I add?** A key with trade permission only, **withdrawals off** and futures permission on. The app verifies the key's permissions with Binance when you add it and refuses keys that can withdraw. The key and secret are kept only on this computer, in the encrypted vault; they are never sent to a server.

**Which exchanges can place real orders?** Binance futures only, for now. Binance orders were run end to end on the Binance test network. The app knows 14 venues. Seven have an order path, and each one goes live only after its own test-network runs pass: Binance has, while Bybit, OKX, Bitget, Gate, BingX and Deribit have not yet, so switching real money on for them is refused. Their keys still work for the account view and for closing positions on the **Exchange** tab. Deribit has no per-position isolated margin, so it stays off for new entries even after its run. The other seven (HTX, Phemex, CoinEx, Kraken Futures, Bitfinex, Hyperliquid, WOO X) give price data and paper trading only, and take no key. Hyperliquid's orders are being tested on its test network and are not in this build. WOO X is not planned for real orders in this release. Kraken Futures has no test network to run the check on. The **Venues** table under **Exchange keys** shows where each one stands. MEXC is price data only: it opens futures orders by API only to approved institutional accounts. Bot decisions use Binance prices on every exchange. "Price sources" in the status bar counts the exchanges whose prices the app reads, including price-only ones that are not in that table.

**What is the vault, and what if I forget its password?** The vault is the encrypted store of your keys on this computer. There is no password recovery: if you forget it, **Reset vault** deletes the vault and every key in it, and you add your keys again. While real money holds an open position the vault cannot be locked or reset and keys cannot be changed: **Remove** then lists the Live bots that hold it, with a link to each. Otherwise **Remove** takes one click, with **Undo** for 12 seconds.

**How do I change the auto-lock time?** In **Auto-lock after** on the **Exchange keys** tab: 5 min, 15 min, 30 min, 1 h, 4 h, 8 h, 12 h, 24 h, 1 week or 1 month. The time counts from your last activity in the window. A vault that holds no key stays unlocked. Long durations mean the keys stay open as long as the computer stays on.

![Devices tab: phone pairing](shot:settings-devices)

**What can I do from my phone?** A paired phone can see the bots' status, stop the bots and close everything; the work stays on this computer. **Create QR** makes a single-use code valid for 2 minutes. Do not share the code or take a screenshot of it.

![About tab: version and updates](shot:settings-about)

**How do updates arrive?** The app checks shortly after launch and every 6 hours. When a new version exists, **Install and restart** installs it. After any restart, positions and cycles are restored, and paper bots that were running carry on by themselves if they pass their start checks again; the [DCA bots](#/faq?s=dca-bots) section lists them. A bot on real money comes back stopped and waits for you. Every update is verified against the signing key built into the app before it installs. Updates do not install while real money is open.

## Account {#account}

![Account page: the ribqa.com account](shot:account)

Your ribqa.com account. Signed out, the page says what works without one and has **Sign in** and **Create a free account**. Signed in, at the top: your name and email, the membership state and plan, **Refresh** and **Sign out**.

- **Membership:** plan, subscription status, valid until (**No end date** during the open beta) and **Last checked**: when the app last read the membership from ribqa.com (at sign-in, at launch and on **Refresh**).
- **What needs an account:** Live bots, backtests on ribqa.com candle history, the market checks before an entry (funding and order book depth), TradingView alerts, notices from the ribqa.com Telegram bot, and linking a phone. Paper DCA, Grid and Pine bots run without one.
- **Sign-in on this computer:** the service, where the sign-in is kept ({{keychain}}) and that the TESTNET build signs in separately.
- **Manage on ribqa.com:** profile and password, billing and API keys open on the website.
- **Right panel:** membership, plan, whether Live bots may open trades, the ribqa.com connection and the number of exchange keys.

**Sign out** asks first. Paper bots keep running, and Live bots open nothing new until you sign in again; their open trades stay managed. Bots, positions, history and exchange keys stay on this computer.

**Do I need an account?** Not for paper. Set a vault password at first launch and you can create and run paper DCA, Grid and Pine bots. At the Cautious and Calm risk levels, Pine bots and New trade need funding and order book data that ribqa.com sends only to signed-in users, so they open nothing until you sign in; the page says so. Real money always needs a signed-in, active ribqa.com account. **Sign in** is in the header, on the Account page and next to each feature that needs it.

**I also use the TESTNET build. Why does it ask me to sign in?** Each build keeps its own sign-in and its own vault entry in {{keychain}}, so signing in, signing out or resetting the vault in one build does not touch the other. Sign in once in the TESTNET build. Its vault moves to the build's own entry the first time you unlock it there.
