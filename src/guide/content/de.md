# Anleitung für DCA- und Grid-Bots

Diese Anleitung ist für alle, die noch nie einen DCA- oder Grid-Bot genutzt haben. Sie müssen nicht alles lesen: Die ersten beiden Abschnitte reichen für den Start, der Rest ist zum Nachschlagen.

> DCA- und Grid-Bots laufen standardmäßig in der **Simulation**: Keine Order erreicht die Börse, und Sie können kein Geld verlieren. Echtes Geld gibt es nur bei einem Bot, den Sie auf **Live** stellen (Binance Futures), nachdem Sie **LIVE** eingegeben haben, während der eingesetzte Betrag angezeigt wird. Details: [Echtgeld](#/guide?s=real-money).

## Start in 5 Minuten {#start}

1. Öffnen Sie [Vorlagen](#/presets) in der Seitenleiste.
2. Wählen Sie eine Vorlage, bei der in der Spalte „Ergebnis“ **In Prüfung** steht, und klicken Sie auf **Anpassen**.
3. Wählen Sie als **Paar** einen großen, liquiden Coin (BTCUSDT, ETHUSDT).
4. Geben Sie ein **Budget** ein. Es ist simuliert, echtes Geld brauchen Sie nicht.
5. Prüfen Sie, dass im Bereich **Zusammenfassung** rechts „Budgetprüfung: Passt“ steht und das Budget mindestens so hoch ist wie die Zeile **Mindestbudget**.
6. Klicken Sie auf **Erstellen und starten**.

**Budget bei einer Neuinstallation:** Das simulierte Guthaben beträgt 1000 USDT auf der Stufe Vorsichtig, daher dürfen alle DCA- und Grid-Bots zusammen höchstens 200 USDT nutzen. DCA Long Klassisch braucht mindestens 176,98 USDT und passt. DCA Long Weit braucht mindestens 218,10 USDT und passt erst, wenn Sie das Guthaben oder die Stufe unter [Risiko & Schutz](#/risk) erhöhen. Die Erstellungsseite senkt das Startbudget auf den Betrag, der unter der Obergrenze frei ist, sofern das Minimum der Vorlage damit noch erreicht wird; andernfalls nennt ein Banner das Minimum und verlinkt auf Risiko & Schutz.

Der Bot handelt jetzt in der Simulation mit echten 1-Minuten-Kursen, Gebühren eingerechnet. Verfolgen Sie ihn auf der Bot-Seite unter **Zyklen**.

Am schnellsten lernen Sie, wenn Sie eine Vorlage ein paar Tage laufen lassen, bevor Sie an einer Einstellung drehen.

## Grundbegriffe {#concepts}

Jeder Begriff unten ist eine Einstellung im Formular.

| Begriff | Bedeutung | Warum es wichtig ist |
|---|---|---|
| **Spot** | Sie kaufen den Coin tatsächlich | Kein Hebel, keine Liquidation; Sie gewinnen nur, wenn der Kurs steigt |
| **Futures** | Sie handeln einen Kontrakt auf den Kurs des Coins | Sie können an Anstiegen (Long) und an Rückgängen (Short) verdienen; Hebel ist möglich |
| **Long** | Sie gewinnen, wenn der Kurs steigt | Ein Long-DCA kauft stufenweise, während der Kurs fällt |
| **Short** | Sie gewinnen, wenn der Kurs fällt | Ein Short-DCA verkauft stufenweise, während der Kurs steigt |
| **Hebel** | Eine Position, die größer ist als Ihr Budget | Bei 5x entspricht eine Kursbewegung von 1 % 5 % Ihres Budgets, bei Gewinnen wie bei Verlusten |
| **Margin** | Sicherheit, die für die Position zurückgelegt wird | Bei isolierter Margin ist nur das Budget dieses Bots im Risiko |
| **Liquidation** | Die Börse schließt zwangsweise eine Position, deren Verlust die Sicherheit aufgebraucht hat | Das größte Risiko eines Bots mit Hebel ohne Stop: Das ganze Zyklusbudget ist weg |
| **Maker-Gebühr** | Gebühr für eine wartende Limit-Order, die ausgeführt wird (0,02 %) | Nachkauf-Orders und Take-Profit sind Limit-Orders: günstig |
| **Taker-Gebühr** | Gebühr für eine sofortige Market-Order (0,05 %) | Basis-Order, Stop-Loss und Trailing-Ausstieg sind Market-Orders |
| **Slippage** | Eine Market-Order wird etwas schlechter ausgeführt als erwartet (0,02 %) | Die Simulation rechnet sie bei jeder Market-Order ein |
| **Funding** | Eine Gebühr, die bei Futures alle 8 Stunden zwischen Longs und Shorts gezahlt wird | Verteuert eine Position, die lange gehalten wird |

Eine **1x-Long-Futures**-Position kommt dem Spot-Kauf sehr nahe: keine Liquidation, nur der Unterschied beim Funding.

## So funktioniert DCA {#dca}

DCA (Dollar Cost Averaging, Durchschnittskosteneffekt) kauft etwas nach, während der Kurs fällt, sodass auch der durchschnittliche Kaufpreis sinkt. Schon eine kleine Erholung bringt die Position dann ins Plus.

Ein DCA-Bot arbeitet in **Zyklen**:

1. Die **Basis-Order** kauft sofort zum Marktpreis.
2. Fällt der Kurs, werden **Nachkauf-Orders** auf vorher festgelegten Stufen ausgeführt, und der durchschnittliche Einstieg sinkt.
3. Steigt der Kurs um den **Take-Profit**-Prozentsatz über den durchschnittlichen Einstieg, wird die ganze Position verkauft.
4. Der Zyklus schließt, und der Bot beginnt sofort einen neuen.

### Ein Rechenbeispiel

Die Vorlage `dca_long_classic`, 1.000 USDT Budget, 1x, Coin-Kurs 100. 8 Nachkauf-Orders; erster Abstand 2,5 %, Abstandsfaktor 1,3, Volumenfaktor 1,4, Take-Profit 2 %.

| Order | Rückgang ab Start | Kurs | Ordergröße | Investiert gesamt | Durchschnittlicher Einstieg | Verkaufskurs (Take-Profit) |
|---|---|---|---|---|---|---|
| Basis | 0 % | 100,00 | 28,3 | 28,3 | 100,00 | 102,00 |
| Nachkauf 1 | 2,5 % | 97,50 | 28,3 | 56,5 | 98,73 | 100,71 |
| Nachkauf 2 | 5,75 % | 94,25 | 39,6 | 96,1 | 96,84 | 98,77 |
| Nachkauf 3 | 9,98 % | 90,03 | 55,4 | 151,4 | 94,23 | 96,11 |
| Nachkauf 4 | 15,47 % | 84,53 | 77,5 | 229,0 | 90,71 | 92,52 |
| Nachkauf 5 | 22,61 % | 77,39 | 108,5 | 337,5 | 85,95 | 87,67 |
| Nachkauf 6 | 31,89 % | 68,11 | 152,0 | 489,4 | 79,49 | 81,08 |
| Nachkauf 7 | 43,96 % | 56,04 | 212,7 | 702,2 | 70,55 | 71,96 |
| Nachkauf 8 | 59,64 % | 40,36 | 297,8 | 1.000,0 | 57,69 | 58,85 |

Aus der Tabelle:

- Kleine Rückgänge schließen schnell. Fällt der Kurs auf 94,25 und steigt wieder auf 98,77, schließt der Zyklus mit Gewinn, obwohl der Kurs noch unter dem Startkurs liegt.
- Der Großteil des Budgets wartet weit unten. Die ersten drei Orders nutzen nur 15 % des Budgets, die letzten zwei 51 %.
- Die Leiter deckt einen Rückgang von 59,6 % ab. Darunter kann der Bot nicht mehr nachkaufen; er hält die Position und wartet auf eine Erholung.
- Jeder Zyklus bringt etwa 2 % dessen, was er investiert hat; der Ertrag entsteht also aus vielen kurzen Zyklen.

### Das Risiko bei DCA

Das Hauptrisiko bei DCA ist ein langer Rückgang ohne Erholung. Ohne Stop hält der Bot einfach weiter: Das Budget bleibt gebunden, und ein nicht realisierter Verlust wird angezeigt. In unseren Tests blieb der längste Zyklus 329 Tage offen.

Hebel macht aus diesem Risiko eine Liquidation. Ein 1x-Long kann nicht liquidiert werden; ein 5x-Long wird etwa 20 % unter seinem durchschnittlichen Einstieg liquidiert. Ein Short kann schon bei 1x liquidiert werden, wenn sich der Kurs ungefähr verdoppelt. Deshalb verlangt die App eine Bestätigung („Liquidation möglich, kein Stop“), sobald die Zusammenfassung einen Liquidationskurs zeigt und kein Stop davor liegt: der Hebel-Stop auf 0, dazu ein DCA mit ausgeschaltetem Stop-Loss oder ein Grid mit ausgeschaltetem **Stop außerhalb des Bereichs**. Der Hebel-Stop ist standardmäßig an (20 % der Margin) und liegt immer vor der Liquidation; ein Bot mit diesem Stop bekommt die Frage also nicht.

## So funktioniert Grid {#grid}

Ein Grid-Bot teilt den Preisbereich, den Sie festlegen, in gleiche Stufen. Er legt auf jede Stufe unter dem Startkurs eine Kauforder und auf jede Stufe darüber eine Verkaufsorder.

- Wird ein Kauf ausgeführt, kommt eine Stufe höher ein Verkauf.
- Wird ein Verkauf ausgeführt, kommt eine Stufe tiefer ein Kauf.
- Jedes Mal, wenn der Kurs eine Stufe nach unten und wieder nach oben durchläuft, wird der Gewinn einer Stufe mitgenommen.

### Ein Rechenbeispiel

Kurs 100, Bereich 10 % darunter und 10 % darüber (90 bis 110), 20 geometrische Intervalle.

- Jede Stufe ist etwa **1,008 %** breit.
- Kauf und Verkauf sind Maker-Orders (je 0,02 %). Nach Gebühren bringt jede Stufe etwa **0,97 %**.
- Pendelt der Kurs innerhalb des Bereichs hin und her, summieren sich diese kleinen Gewinne.

### Das Risiko bei Grid

Ein Grid verliert, wenn **der Kurs den Bereich verlässt**:

- **Unterhalb des Bereichs** sind alle Käufe ausgeführt, und die Verkäufe warten: Sie halten Coins, die weniger wert sind.
- **Oberhalb des Bereichs** ist alles verkauft: Sie verpassen den Rest des Anstiegs.

**Stop außerhalb des Bereichs** schließt das Grid, sobald der Kurs einen festgelegten Prozentsatz jenseits des Bereichs gehandelt wird, und begrenzt so den Verlust. In unseren Tests schnitten die Grid-Varianten insgesamt schlecht ab: Lange Seitwärtsphasen sind an echten Märkten selten, Trends häufig.

## Welcher Bot für welchen Markt {#which-bot}

Niemand kennt die Richtung des Marktes sicher. Diese Tabelle ist ein Ausgangspunkt, keine Beratung. Das echte Testergebnis jeder Vorlage steht in der Spalte „Ergebnis“ unter [Vorlagen](#/presets).

| Markt | Bot | Warum | Achtung |
|---|---|---|---|
| Langfristig steigend, häufige Rücksetzer | DCA Long Klassisch | Kauft in Rücksetzern günstiger, verkauft bei der Erholung | Test bestanden; in einer langen Abwärtsphase bleibt das Budget gebunden |
| Unklar, große Coins | DCA Long, Vorlage Weit | Eine tiefe Leiter hält lange Rückgänge durch | Test bestanden; der Gewinn kommt langsamer |
| Fallend | DCA Short | Verkauft stufenweise in Anstiegen, schließt beim Rückgang | Beide Short-Vorlagen wurden im Test bei 1x liquidiert |
| Seitwärts, enges Band | Grid neutral | Verdient daran, dass der Kurs hin und her pendelt | Jede Grid-Vorlage hat im Test Geld verloren |
| Langsam steigend | Grid Long mit Trailing nach oben | Der Bereich folgt dem Kurs nach oben | Test nicht bestanden |
| Sehr volatiler Altcoin | DCA Long, Altcoin-Vorlage, kleines Budget | Eine weite Leiter hält heftige Bewegungen durch | Test nicht bestanden; der Coin erholt sich vielleicht nicht |

Allgemeine Regeln:

- Beginnen Sie mit großen, liquiden Coins. Vorlagen, die auf den Top-5-Coins getestet wurden, verhalten sich auf kleinen Coins anders.
- Beginnen Sie mit 1x: Hebel erhöht das Risiko.
- Lassen Sie nicht mehrere Bots auf einem Coin laufen. Die App erlaubt einen Bot pro Coin, Markt und Seite.

## Vorlagen und ihre Testergebnisse {#templates}

Jede Vorlage unter [Vorlagen](#/presets) wurde mit demselben Simulator auf 2 Jahren Binance-Futures-Daten getestet. Gebühren, Slippage und die ungünstigste Reihenfolge der Bewegungen innerhalb jeder Kerze sind eingerechnet. Jede Zahl gilt pro Bot und Monat: jeden Monat ein neuer 1000-USDT-Bot pro Paar; ein Zyklus, der am Monatsende noch offen ist, läuft weiter, bis er schließt. Es ist nicht ein einzelner Bot, der monatelang läuft. Die Ergebnisse sind in drei Zeiträume geteilt:

- **Training (TRAIN):** Oktober 2024 bis Juni 2025.
- **Validierung (VALID):** Juli 2025 bis Januar 2026.
- **Test (TEST):** Februar 2026 bis September 2026. Die Einstellungen wurden gewählt, ohne diesen Zeitraum anzusehen.

Eine Vorlage erhält **Prüfungen bestanden** nur, wenn Folgendes gilt:

1. Die durchschnittliche Rendite pro Bot und Monat ist in allen drei Zeiträumen positiv.
2. Im Testzeitraum liegt das untere Ende des 95-%-Konfidenzintervalls über null.
3. Alle 8 Testmonate sind positiv.
4. Nichts wurde liquidiert.

Eine Vorlage, die auch nur einen Punkt verfehlt, erhält **Nicht bestanden**, zusammen mit den verfehlten Prüfungen. Diese Vorlagen bleiben zum Lernen und Ausprobieren in der Liste; die App fragt nach, bevor Sie eine davon verwenden.

### Ergebnis des Tests vom 3. Oktober 2026

**Mit der vorherigen Stop-Regel getestet.** Jede Zahl in diesem Abschnitt entstand mit dem alten Stop der jeweiligen Vorlage. Seit 0.4.0 nutzt jede DCA- und Grid-Vorlage den Hebel-Stop (20 % der Margin geteilt durch den Hebel, gemessen ab dem durchschnittlichen Einstieg), und ein Bot pausiert nach einem Stop-Loss. Die Tests wurden mit diesem Stop noch nicht wiederholt; ein Bot, den Sie heute aus einer Vorlage starten, kann also besser oder schlechter abschneiden als diese Zahlen.

**2 von 12** Vorlagen haben alle vier Prüfungen bestanden:

| Vorlage | Testzeitraum, pro Bot und Monat | Schlechtester Drawdown eines Bots |
|---|---|---|
| DCA Long Klassisch | +1,90 % | −20,7 % |
| DCA Long Weit | +1,45 % | −15,8 % |

**Wiederholt am 9. Oktober 2026.** Im selben Testfenster (bis 27. September) bestehen beide weiterhin; die Zahlen oben stammen aus dieser Wiederholung. Mit dem Oktober verfehlen beide eine Prüfung, „jeder Testmonat positiv“: In den ersten 8,5 Tagen des Oktobers, als die großen Coins um 1 bis 15 % fielen und jeder Zyklus noch offen war, lag Klassisch bei −0,44 % und Weit bei −0,14 % pro Bot und Monat. Beide stehen auf **In Prüfung**, und die Prüfungen werden am 1. November erneut ausgewertet, wenn der Oktober vollständig ist. Keine andere Vorlage hat bestanden, und keiner der sechs neuen Kandidaten, die an diesem Tag getestet wurden, wurde zur Vorlage.

Die anderen Vorlagen:

- **DCA Long Schnell** schnitt im Testzeitraum sehr gut ab (+5,63 % pro Bot und Monat), verlor in der Validierung aber 6,84 % pro Bot und Monat. Eine kurze Leiter verbraucht das Budget bei einem heftigen Rückgang früh.
- **DCA Long BTC** verdiente in zwei Zeiträumen Geld und verlor in der Validierung leicht.
- **DCA Long Altcoins** verlor im Test Geld; ihr schlechtester Bot verlor 97 % seines Budgets.
- **DCA Long mit Stop** verkaufte wegen des Stops am Tief und verpasste die Erholung; in der Validierung verlor sie.
- Beide **DCA Short**-Vorlagen wurden **selbst bei 1x liquidiert**. Ein 1x-Short wird liquidiert, wenn sich der Kurs ungefähr verdoppelt, und das kann bei Krypto innerhalb von Monaten passieren.
- Alle vier **Grid**-Vorlagen verloren in den meisten Zeiträumen Geld. Als der Kurs den Bereich verließ, schlossen sie per Stop oder Zeitlimit mit Verlust.

### Die Spalten

| Spalte | Bedeutung |
|---|---|
| Test pro Bot und Monat | Durchschnittliche Rendite pro Bot und Monat im Testzeitraum, in % des Budgets |
| 95-%-Intervall | Das Konfidenzintervall dieses Durchschnitts. Je schmaler und je weiter von null entfernt, desto verlässlicher |
| Positive Monate | Profitable Testmonate / alle Testmonate |
| Drawdown | Der tiefste Drawdown des schlechtesten Bots im Testzeitraum |
| Ergebnis | Prüfungen bestanden oder Nicht bestanden |
| Simuliert seit 8. Okt. | Die Vorlage, seit dem 8. Okt. 2026 auf dem Server vorwärts gerechnet, simuliert, ohne Geld. Gesamtrendite seit dem Start, nicht pro Monat. Vor 30 Tagen keine Rangfolge |

**Eine Vorlage bleibt nur verknüpft, solange Ihr Bot ihr entspricht.** Name und Budget können Sie frei ändern; jede andere Änderung löst die Verknüpfung, und das Formular sagt das. Das Banner nennt die Paare, auf denen die Vorlage getestet wurde. Reine BTC-Vorlagen brauchen BTCUSDT. Bei Vorlagen, die auf einer Rangliste getestet wurden (die Top 5 nach Volumen oder die Paare der Altcoin-Vorlage auf den Rängen 6 bis 15), sagt das Banner, dass Ihr Paar nicht gegen diese Liste geprüft wird.

> Eine historische Simulation garantiert keine künftigen Renditen. Die Daten enthalten keine lange Abwärtsphase wie 2022. Eine bestandene Vorlage zeigt nur, dass sie in diesen 2 Jahren unter diesen Regeln funktioniert hat.

## DCA-Einstellungen im Einzelnen {#dca-settings}

### Abschnitt Bot

| Einstellung | Was sie bewirkt | Empfehlung |
|---|---|---|
| Name | Woran Sie den Bot in Listen erkennen | Schreiben Sie Coin und Strategie hinein: „BTC DCA weit“ |
| Markt | Spot oder Futures | Futures 1x kommt Spot sehr nahe und erlaubt Short; ein 1x-Short wird liquidiert, wenn sich der Kurs ungefähr verdoppelt |
| Richtung | Long oder Short | Im Zweifel Long |
| Paar | Welcher Coin | Große, liquide Coins |
| Budget | Das Maximum, das dieser Bot nutzen darf | Ein kleiner Teil Ihres Gesamtguthabens |
| Hebel | Positionsmultiplikator | 1x |

### Orders und Ausstiege

| Einstellung | Was sie bewirkt | Wirkung |
|---|---|---|
| Ordergröße | „Ans Budget skaliert“: Die Leiter wird auf das ganze Budget bemessen. „Feste USDT“: Sie geben die Größen selbst ein | Skaliert garantiert, dass die Leiter ins Budget passt |
| Max. Nachkauf-Orders | Wie viele zusätzliche Käufe | Mehr Orders halten tiefere Rückgänge durch, aber jede ist kleiner |
| Abstand zur ersten Nachkauf-Order | Wie weit unter dem Start der erste Zusatzkauf liegt | Klein kauft oft, groß beginnt tiefer |
| Abstandsfaktor Nachkauf-Orders | Jeder Abstand als Vielfaches des vorherigen | Über 1 werden die Stufen weiter, und die Leiter reicht tiefer |
| Volumenfaktor Nachkauf-Orders | Jede Order als Vielfaches der vorherigen | Groß senkt den Durchschnitt schnell, bündelt das Budget aber weit unten |
| Take-Profit | Wie weit über dem Durchschnitt verkauft wird | Klein heißt häufige kleine Gewinne, groß seltene große Gewinne |
| Trailing-Take-Profit | Auf Höhe des Take-Profits verkauft er nicht sofort, sondern folgt dem Hoch | **Der Trailing-Abstand muss unter dem Take-Profit liegen.** In Tests hat es die Ergebnisse meist verschlechtert |
| Größter Verlust auf die Margin am Stop | Der Hebel-Stop: Er liegt diesen Prozentsatz geteilt durch den Hebel vom durchschnittlichen Einstieg entfernt (20 % bei 2x = 10 % darunter), nie jenseits von 80 % des Abstands zur Liquidation. Nachkauf-Orders, die er zuerst erreichen würde, entfallen; das Formular sagt, wie viele übrig bleiben. Wird angezeigt, solange Ihr eigener Stop-Loss aus ist; 0 schaltet ihn aus | Bleiben Sie bei 20 %, wenn Sie keinen Grund für etwas anderes haben |
| Stop-Loss | Ihr eigener Stop statt des Hebel-Stops. Steigt so weit unter dem Durchschnitt zum Marktpreis aus. Er muss jenseits der letzten Nachkauf-Order und vor dem Liquidationskurs jeder Order liegen; einen Stop jenseits der Liquidation lehnt das Formular ab. Wenn Sie ihn einschalten, schlägt das Formular einen passenden Wert vor | Begrenzt den Verlust, kann aber am Tief verkaufen und die Erholung verpassen |
| Max. Zyklusdauer | Verkauft den Zyklus zum Marktpreis, wenn die Zeit erreicht ist; ein laufender Bot beginnt nach der Pause einen neuen Zyklus | Ein kurzes Limit schließt mehr Zyklen mit Verlust |

**Ein leeres Formular** startet mit der Leiter von DCA Long Klassisch, mit eingeschaltetem Drawdown-Stop, eingeschalteter BTC-Haltesperre und eingeschaltetem Portfolio-Schutzschalter; es ist also nicht diese Vorlage. Ein Hinweis über dem Formular nennt die Vorlagen, die ihre Prüfungen bestanden haben; ein leeres Grid-Formular sagt, dass 0 von 4 Grid-Vorlagen bestanden haben.

**Abdeckung der Leiter:** Der Bereich Zusammenfassung zeigt „Preisabdeckung“, also wie weit unter dem Start die letzte Nachkauf-Order liegt. Die Abdeckung sollte größer sein als die bisherigen heftigen Rückgänge des Coins.

## Grid-Einstellungen im Einzelnen {#grid-settings}

| Einstellung | Was sie bewirkt | Empfehlung |
|---|---|---|
| Preisbereich | „Relativ %“: in jedem Zyklus um den Startkurs gelegt. „Feste Preise“: Sie geben den unteren und den oberen Preis ein | Relativ für Einsteiger |
| Unten / Oben | Breite des Bereichs | Etwa die Schwankung des Coins in den letzten Wochen |
| Grid-Intervalle | Wie viele Stufen | Mehr Stufen heißen häufigere, aber kleinere Gewinne; der Gewinn pro Stufe muss über den Gebühren bleiben |
| Abstand | Geometrisch: gleicher Prozentsatz. Arithmetisch: gleiche Preisdifferenz | Geometrisch |
| Grid-Modus | Neutral: keine Position zum Start. Long: kauft zum Start. Short: verkauft zum Start | Neutral in einem Seitwärtsmarkt |
| Stop außerhalb des Bereichs | Schließt das Grid, sobald der Kurs so weit jenseits des Bereichs gehandelt wird | Eingeschaltet lassen |
| Größter Verlust auf die Margin am Stop | Der Hebel-Stop, gemessen ab dem durchschnittlichen Einstieg des offenen Bestands des Grids: dieser Prozentsatz geteilt durch den Hebel, nie jenseits von 80 % des Abstands zur Liquidation. Kaufstufen unter einem Long-Stop (Verkaufsstufen über einem Short-Stop) erhalten keine Order, und das Budget verteilt sich auf die übrigen Stufen; die Zahl der Grid-Intervalle bleibt wie eingestellt. 0 schaltet ihn aus | Bleiben Sie bei 20 %, wenn Sie keinen Grund für etwas anderes haben |
| Trailing nach oben | Bei einem Long-Grid wandert der Bereich mit dem Kurs nach oben | In einem langsam steigenden Markt |
| Take-Profit auf Zyklusgewinn | Schließt, sobald der Gewinn des Zyklus diesen Anteil des Budgets erreicht | Optional |

Prüfen Sie **„Gewinn pro Grid nach Gebühren“** im Bereich Zusammenfassung. Unter 0,3 % sind die Stufen zu eng, und die Gebühren fressen den Gewinn.

## Start, Neustart und Schutz {#protection}

| Einstellung | Was sie bewirkt |
|---|---|
| Startbedingung | „Sofort“ oder „Preisauslöser“: startet, wenn der Kurs Ihr Niveau erreicht |
| Pause zwischen Zyklen | Minuten Wartezeit, nachdem ein Zyklus geschlossen hat |
| Anzahl der Zyklen begrenzen | Der Bot stoppt nach so vielen Zyklen |
| Nach einem Stop-Loss | Der Bot pausiert immer („Pausiert nach Stop-Loss“) und wartet auf **Fortsetzen** |
| Preisbereich-Filter | Kein neuer Zyklus, solange der Kurs außerhalb dieses Bands liegt |
| Endzeit | Kein neuer Zyklus nach diesem Datum |
| Drawdown-Stop des Bots | Schließt und stoppt, sobald das Kapital des Bots um diesen Anteil des Budgets unter seinen Höchststand fällt. Berührt eine Kerze sowohl diesen Stop als auch den Take-Profit, gilt der Stop: Die ungünstige Bewegung wird als erste angenommen |
| Neue Zyklen anhalten, solange die Long-Pause aktiv ist | Kein neuer Zyklus, solange die Long-Pause aktiv ist, die ribqa.com setzt; offene Zyklen laufen weiter |
| Portfolio-Schutzschalter | Schließt alle Bots darin, sobald ihr gemeinsamer Verlust 15 % erreicht |

**Bei DCA hat Schutz einen Preis.** DCA verdient, indem es den Rückgang aussitzt und in die Erholung verkauft. Jeder Schutz, der am Tief schließt, kann diese Erholung verpassen. Im Test von `dca_long_classic` fiel das 2-Jahres-Ergebnis mit eingeschaltetem Portfolio-Schutzschalter von +41,5 % auf +29,8 %. Ob Sie Schutz einschalten, ist Ihre Risikoentscheidung: weniger Gewinn, begrenzter Verlust.

## Ihr Risiko berechnen {#risk}

Beantworten Sie drei Fragen, bevor Sie einen Bot starten:

1. **Was verliere ich im schlimmsten Fall?** Die Zeile „Schlechtester Fall“ im Bereich Zusammenfassung nennt den Ausstieg, der zuerst kommt: am Stop-Loss, am Drawdown-Stop oder bei der Liquidation. Nur wenn es keinen davon gibt, steht dort „Unbegrenzt: kein Stop“. Bei einem 1x-Long-DCA ohne Stop ist der theoretische Verlust das ganze Budget, wenn der Coin auf null fällt.
2. **Wie lange kann das Budget gebunden bleiben?** Ein DCA ohne Stop hält das Budget bis zu einer Erholung. Rechnen Sie damit, Monate zu warten.
3. **Wie weit ist die Liquidation entfernt?** Bei einem DCA mit Hebel zeigt die Zeile „Letzte Order bis Liquidation“ im Bereich Zusammenfassung, wie weit der Kurs nach der letzten Nachkauf-Order noch laufen kann.

**Budgetregel:** Je nach Risikostufe dürfen alle DCA- und Grid-Budgets zusammen eine Obergrenze von 20 % bis 80 % Ihres angegebenen Guthabens nicht überschreiten. Die Obergrenze steht unter [Risiko & Schutz](#/risk). Ein Bot hat außerdem ein **Mindestbudget**, angezeigt unter dem Feld Budget und in der Zusammenfassung: das kleinste Budget, bei dem jede Order mindestens so groß ist wie die kleinste Order, die das Paar annimmt (5 USDT bei den meisten Paaren, mehr bei BTCUSDT-Futures).

## Backtest: erst an der Vergangenheit ausprobieren {#backtest}

Die Seite [Backtest](#/backtest) lässt eine Einstellung mit derselben Engine auf vergangenen Kursen laufen.

1. Wählen Sie Strategietyp, Coin und Einstellungen.
2. Wählen Sie den Zeitraum (30 Tage bis 2 Jahre oder benutzerdefiniert) und das Kerzenintervall. Kürzere Kerzen (15 Min., 1 Std.) bilden Bewegungen innerhalb einer Kerze genauer ab.
3. Klicken Sie auf **Backtest starten**.

### Den Bericht lesen

| Feld | Bedeutung |
|---|---|
| Netto | Gesamtgewinn oder -verlust am Ende des Zeitraums, in % des Budgets |
| Max. Drawdown | Der tiefste Rückgang des Kapitals vom Höchststand, gemessen an den Schlusskursen des gewählten Kerzenintervalls. Simulations-Bots nutzen 1-Minuten-Kerzen; ein längeres Intervall zeigt also weniger vom Drawdown |
| Zyklen | Geschlossene Zyklen; „+1“ heißt, dass am Ende noch ein Zyklus offen war |
| Ausstiegsgrund | Take-Profit, Trailing-Take-Profit, Stop-Loss, Liquidation, Drawdown-Stop |
| Abdeckung | Wie viele der angeforderten Kerzen in den Daten vorhanden waren |

### Fallen beim Backtest

- **Ein Zeitraum täuscht.** In einem steigenden Monat sieht jeder Long-DCA gut aus. Testen Sie auch einen Zeitraum mit Rückgang.
- **Auf das Ergebnis hin einstellen.** Wer die Einstellungen immer wieder am selben Zeitraum ändert, um das beste Ergebnis zu finden, lernt die Vergangenheit auswendig, nicht die Zukunft. Probieren Sie das Gefundene an einem anderen Zeitraum aus.
- **Der Trefferquote vertrauen.** Ein Bot, der 24 Zyklen gewinnt und in einem liquidiert wird, liegt insgesamt im Minus.

## Während ein Bot läuft {#running}

| Zustand | Bedeutung |
|---|---|
| Aktiv | Darf neue Zyklen öffnen |
| Pausiert | Öffnet keinen neuen Zyklus; ein offener Zyklus läuft mit Take-Profit und Stop weiter |
| Gestoppt | Öffnet keinen neuen Zyklus, kein offener Zyklus |
| Beendet | Durch Liquidation oder verbrauchtes Budget beendet; duplizieren Sie ihn, um ihn neu einzurichten |

| Schaltfläche | Was sie bewirkt |
|---|---|
| Starten | Erscheint statt Fortsetzen bei einem Bot, der noch nie lief |
| Fortsetzen | Lässt einen pausierten oder gestoppten Bot wieder neue Zyklen öffnen |
| Stoppen | Stoppt einen Bot ohne offenen Zyklus |
| Neue Einstiege pausieren | Stoppt neue Zyklen, lässt den offenen unberührt |
| Stoppen und Position schließen | Schließt den offenen Zyklus sofort zum Marktpreis |
| Duplizieren | Öffnet ein neues Bot-Formular mit denselben Einstellungen |
| Löschen | Entfernt einen gestoppten Bot ohne Position aus der Liste; sein Verlauf bleibt erhalten |

**Notfall:** **Alle schließen** unter [Positionen & Orders](#/positions) schließt jede Position und jeden DCA-/Grid-Zyklus und stoppt die Bots. Bei Bots mit Echtgeld wird ihre Binance-Position beim nächsten Durchlauf (wenige Sekunden) zum Marktpreis geschlossen. Um eine beliebige Position direkt auf Ihrem Binance-Konto zu schließen, nutzen Sie [Positionen & Orders → Börse](#/positions?tab=exchange).

**Nach einem Neustart der App** laufen Simulations-Bots, die aktiv waren, von selbst weiter, die ältesten zuerst, sofern sie die Startprüfungen erneut bestehen: Hebel innerhalb des Maximums der Risikostufe, gültige Einstellungen, die Budgetobergrenze und das Guthaben. Ein Bot, der eine Prüfung nicht besteht, bleibt gestoppt, mit einem Hinweis auf seiner Seite („Nach dem Neustart nicht fortgesetzt“). Ein Bot, dessen offener Zyklus sich nicht lesen lässt, bleibt ebenfalls gestoppt, und ein Bot mit Echtgeld kommt gestoppt zurück. Offene Zyklen werden in jedem Fall weiter verwaltet. Eine Zwangsschließung, die keinen Kurs fand, bleibt vorgemerkt und wird nach dem Neustart erneut versucht.

## Echtgeld {#real-money}

Jeder Bot läuft in der **Simulation** oder **Live**; das wählen Sie im Bereich **Modus** des Erstellungsbildschirms (Simulation ist voreingestellt). Lassen Sie einen Bot zuerst in der Simulation laufen und beobachten Sie, wie er sich verhält. Ein Simulations-Bot kann später über dieselben Prüfungen auf Live wechseln und geht zurück in die Simulation, sobald er keine echte Position mehr hält.

**Was nötig ist**

1. Wählen Sie **Live** im Bereich Modus; die Option erscheint nur, wenn die folgenden Punkte erfüllt sind, und listet auf, was fehlt.
2. Ein verifizierter **Binance-Handelsschlüssel** unter [Einstellungen → Börsenschlüssel](#/settings?tab=keys): Futures an, Auszahlungen aus. Schlüssel, die Auszahlungen erlauben, werden abgelehnt. Echtgeld gibt es vorerst nur bei Binance: Die anderen 6 Order-Börsen haben noch keinen vollständigen Durchlauf in ihren eigenen Testnetzen bestanden, daher lässt sich Echtgeld für sie nicht einschalten. Ihre Schlüssel funktionieren weiterhin für die Kontoansicht und zum Schließen von Positionen. Sieben weitere Börsen liefern nur Kursdaten und Simulationshandel.
3. Der Markt des Bots muss **Futures** sein.
4. Ein Schutzniveau: der Hebel-Stop (standardmäßig an), ein Stop-Loss bei DCA, ein Stop außerhalb des Bereichs bei Grid oder ein Drawdown-Stop bei beiden. Der Börsen-Stop liegt auf diesem Niveau.
5. Kein offener Simulationszyklus und keine Position auf dem Symbol in Ihrem Binance-Konto.
6. Sie sind mit einem aktiven Konto bei ribqa.com angemeldet. Simulations-Bots brauchen das nicht.

**So funktioniert es**

- Der Bot entscheidet auf 1-Minuten-Kerzen genau wie in der Simulation. Jeder Kauf, Verkauf und jede Schließung geht als **Market-Order** an Binance (isolierte Margin, Hebel des Bots). Es fallen Taker-Gebühren an, und das Warten auf den Kerzenschluss kann 1 bis 2 Minuten Verzögerung bringen.
- Für die Position liegt immer ein **Stop** bei Binance. Er schützt die Position auch, während die App geschlossen ist.
- Vor der ersten echten Order zeigt der Bildschirm den **eingesetzten Betrag**: höchste riskierte Margin, größte Position, Hebelgrenze und die Pilotphase. Geben Sie zur Bestätigung **LIVE** ein.
- **Nach einem Neustart** kommt ein Live-Bot **gestoppt** zurück und verlangt vor dem Start erneut LIVE (seine echte Position und sein Börsen-Stop werden in der Zwischenzeit weiter verwaltet).
- Der Bereich **Echtgeld** auf der Bot-Seite zeigt die echte Position, den Einstieg, den Börsen-Stop, das realisierte Ergebnis und die letzte Synchronisierung. Die obere Leiste zeigt **Live aktiv: N**; öffnen Sie sie für **Neue Einstiege bei allen Live-Bots stoppen**, das jeden Live-Bot stoppt und entschärft (offene Positionen bleiben unter ihren Börsen-Stops).

**Pilotphase: kleine erste Schritte**

Wenn Sie Echtgeld einschalten, beginnt der Bot mit einer Pilotphase. Bei DCA und Grid senden die ersten 3 echten Zyklen einen verkleinerten Anteil der simulierten Position an Binance (eine Position von etwa 100 USDT). Entscheidungen und Stop-Niveau sind gleich; nur die Menge ist kleiner. Bei einem TradingView- oder Pine-Bot sind die ersten 3 echten Einstiege höchstens 50 USDT groß; liegt das Binance-Minimum für das Symbol höher, werden sie knapp darüber angehoben. **Pilotphase beenden** im Bereich schaltet auf volle Größe; bei DCA und Grid gilt das ab dem nächsten Zyklus.

**Echt vs. Simulation**

Ein DCA- oder Grid-Bot mit Echtgeld erhält auf seiner Seite den Tab **Echt vs. Simulation**. Er vergleicht jede echte Ausführung mit der Ausführung der Simulation im selben Moment: die Preisdifferenz (Slippage, in Basispunkten), ihre Kosten in USDT und die Verzögerung. Positive Slippage sind Kosten. Diese Differenz ist das wichtigste Ergebnis eines Tests.

**Wenn der Bot sich selbst stoppt**

| Situation | Was passiert | Was Sie tun |
|---|---|---|
| Der Börsen-Stop wurde ausgeführt | Ein normaler Stop-Loss; der Bot pausiert („Pausiert nach Stop-Loss“) | Klicken Sie auf **Fortsetzen**, wenn er wieder handeln soll |
| Die Position wurde bei Binance auf anderem Weg geschlossen (Liquidation, manuelles Schließen) | Der Zyklus schließt, und der Bot stoppt | Prüfen Sie den Grund und starten Sie den Bot dann erneut |
| Die Binance-Position weicht von dem ab, was der Bot gesendet hat | Der Bot stoppt; die Position bleibt unter einem Stop | Prüfen Sie die Position bei Binance; schließen Sie sie bei Bedarf unter [Börse](#/positions?tab=exchange) |
| Binance war über 2 Minuten nicht lesbar, während der Bot handelte | Der Bot holt nicht zum heutigen Kurs nach; er stoppt | Prüfen Sie die Position und stellen Sie den Bot zurück auf Simulation |
| Eine Order wurde 3-mal abgelehnt | Der Bot stoppt | Prüfen Sie das Guthaben und die Mindestordergröße |
| Echtgeld wurde für eine Börse eingeschaltet, die ihren Testnetz-Durchlauf nicht bestanden hat | Kein neues Engagement; die echte Position bleibt unter ihrem Stop, und der Bot lässt sich nicht starten | Schließen Sie die Position unter [Börse](#/positions?tab=exchange) und stellen Sie den Bot zurück auf Simulation |

**Solange er läuft, bitte nicht:** den Tresor sperren, Schlüssel ändern oder ein Update installieren. Die App blockiert das ohnehin. Ein Bot mit Echtgeld lässt sich nicht bearbeiten oder löschen, und seine Börse kann sich nicht ändern, solange er echte Positionen hält: Schließen Sie zuerst seine Position und stellen Sie ihn zurück auf Simulation.

## Häufige Fehler {#mistakes}

1. **Hebel erhöhen bei ausgeschaltetem Stop.** Ein einziger heftiger Rückgang nimmt per Liquidation das ganze Budget.
2. **Ein Trailing-Abstand nahe am oder über dem Take-Profit.** Ein Zyklus, der seinen Take-Profit erreicht hat, kann mit Verlust schließen. Das Formular lehnt gleiche oder größere Werte ab.
3. **DCA auf einem kleinen, neu gelisteten Coin.** Solche Coins können Richtung null laufen, ohne sich zu erholen.
4. **Eine kurze Leiter.** Eine Leiter mit 4 Orders, die 15 % abdeckt, ist bei einem gewöhnlichen Krypto-Rückgang aufgebraucht.
5. **Grid in einem Trendmarkt.** Verlässt der Kurs den Bereich, schließt das Grid am Stop mit Verlust oder hält Bestand, der an Wert verliert.
6. **Einen Monat backtesten und verallgemeinern.**

## Häufige Fragen {#faq}

**Kann ich echtes Geld verlieren?** In der Simulation nicht: Keine Order erreicht die Börse. Wenn Sie einen Bot auf [Echtgeld](#/guide?s=real-money) umgestellt haben, ja; jeder Trade dieses Bots findet auf Ihrem Binance-Konto statt.

**Warum hat der Stop-Loss nicht ausgelöst?** Er ist im Formular vielleicht ausgeschaltet: der Hebel-Stop auf 0 und kein eigener Stop-Loss. Ein Bot, der vor 0.4.0 ohne Stop gespeichert wurde, zeigt auf seiner Seite „Kein Stop-Loss gesetzt“, mit **Diesen Stop verwenden**, um den Hebel-Stop hinzuzufügen. Ist er aus, lautet die Warnzeile „Kein Stop: Der Verlust ist unbegrenzt.“ oder, wenn der Drawdown-Stop an ist, „Nur der Drawdown-Stop des Bots begrenzt den Verlust.“

**Warum öffnet der Bot keinen neuen Zyklus?** Prüfen Sie die Hinweise auf der Bot-Seite. Mögliche Gründe: Er pausiert nach einem Stop-Loss und wartet auf **Fortsetzen**, Preisbereich-Filter, Endzeit, Zyklenlimit, BTC-Haltesperre, Portfolio-Schutzschalter, Budgetobergrenze, Hebel über dem Maximum Ihrer Risikostufe, der Bot wurde nach einem Neustart nicht fortgesetzt, oder Preisdaten älter als 3 Minuten.

**Warum kann ich meinen Bot nicht löschen oder bearbeiten?** Löschen und Einstellungen finden Sie nicht in der Bot-Liste, sondern auf der eigenen Seite des Bots: Klicken Sie auf den Namen des Bots; die Einstellungen sind im Tab **Einstellungen**, **Löschen** steht bei den Schaltflächen oben. Solange ein Zyklus offen ist, also solange der Bot eine Position hält, ist Löschen nicht möglich, und Einstellungen, die den Zyklus stören würden, etwa Symbol und Budget, sind gesperrt. Schließen Sie den Zyklus zuerst mit **Stoppen und Position schließen**; danach ist **Löschen** verfügbar. Sie können auch einen neuen Bot erstellen, ohne zu löschen, wenn unter der Budgetobergrenze Platz ist und kein anderer Bot auf demselben Symbol läuft.

**Was bedeutet „Pausiert: Preisdaten älter als 3 Minuten“?** Der Bot hat seit 3 Minuten keinen neuen Kurs erhalten und wartet, statt mit einem alten zu handeln. Meist ist es ein kurzer Ausfall der Börse oder der Internetverbindung. Der Bot läuft von selbst weiter, wenn wieder Kurse kommen; ein Klick auf **Fortsetzen** hilft nicht. Klicken Sie in der Zwischenzeit auf **Stoppen und Position schließen**, wartet auch das Schließen auf einen Kurs, weil die App nie zu einem alten Kurs schließt. Ein neuer Bot hilft während der Wartezeit nicht: Er nutzt dieselbe Kursquelle.

**Warum wirkt der Gewinn klein?** DCA und Grid machen kleine, aber häufige Gewinne. Achten Sie auf die Monatsrendite, nicht auf einen einzelnen Zyklus.

**Bei einer Vorlage steht „Nicht bestanden“. Kann ich sie verwenden?** Ja, aber sie hat mindestens eine der Prüfungen verfehlt. Die App fragt nach, bevor Sie sie verwenden. Probieren Sie sie zuerst im Backtest aus.

**Welchen Coin soll ich wählen?** Beginnen Sie mit den Coins mit dem höchsten Handelsvolumen der letzten 90 Tage. Die meisten Vorlagen wurden auf den Top 5 getestet.

## Glossar {#glossary}

| Begriff | Bedeutung |
|---|---|
| Basis-Order | Der erste Kauf (Long) oder Verkauf (Short) des Zyklus |
| Nachkauf-Order | Ein zusätzlicher Kauf oder Verkauf, wenn sich der Kurs gegen Sie bewegt |
| Durchschnittlicher Einstieg | Der gewichtete Durchschnittspreis aller Käufe im Zyklus |
| Zyklus | Eine Runde von der Basis-Order bis zum Schließen |
| Leiter | Preise und Größen der Basis-Order und aller Nachkauf-Orders |
| Abdeckung | Die größte Kursbewegung, die die Leiter auffangen kann |
| Stufe (Grid) | Der Abstand zwischen zwei benachbarten Grid-Preisen |
| Bestand | Die Coins, die ein Grid hält |
| Nicht realisierter PnL | Gewinn oder Verlust der offenen Position zum aktuellen Kurs |
| Drawdown | Rückgang des Kapitals vom Höchststand bis zum Tiefpunkt |
| Liquidationskurs | Der Kurs, bei dem eine Position mit Hebel zwangsweise geschlossen wird |
| Konfidenzintervall | Der Bereich, in dem der wahre Durchschnitt am wahrscheinlichsten liegt |
