// Finora – Vorlage für Monats- und Jahresberichte (Typst).
//
// Alle Texte und Zahlen kommen fertig formatiert aus data.json, die Farben aus
// dem aktiven Theme. Diese Datei rechnet nur das Layout und die Diagramme.

#let d = json("/data.json")
#let col(name) = rgb(d.theme.at(name))
#let accent = col("accent")
#let ink = col("ink")
#let ink2 = col("ink2")
#let ink3 = col("ink3")
#let hair = col("line")
#let chart1 = col("chart1")

#let tone-color(t, fallback) = if t == "ok" { col("ok") } else if t == "danger" { col("danger") } else { fallback }

#set document(title: d.title + " " + d.period, author: "Finora")
#set page(
  paper: "a4",
  margin: (x: 18mm, top: 16mm, bottom: 20mm),
  footer: context {
    set text(size: 7pt, fill: ink3)
    let current = str(counter(page).get().first())
    let total = str(counter(page).final().first())
    line(length: 100%, stroke: 0.4pt + hair)
    v(-4pt)
    grid(
      columns: (1fr, auto),
      d.footer, d.page.replace("{page}", current).replace("{total}", total),
    )
  },
)
#set text(font: "Hanken Grotesk", size: 8.8pt, fill: ink, lang: d.lang, number-width: "tabular")
#set par(leading: 0.6em, spacing: 0.9em)

// ---------- Bausteine ----------

#let section-title(title) = block(sticky: true, above: 20pt, below: 8pt, text(size: 10.5pt, weight: 700, title))

#let tile(t) = block(
  width: 100%,
  stroke: 0.6pt + hair,
  radius: 5pt,
  inset: (x: 9pt, y: 8pt),
  stack(
    spacing: 6pt,
    text(size: 6.6pt, weight: 600, fill: ink3, tracking: 0.5pt, upper(t.label)),
    text(size: 13.5pt, weight: 700, fill: tone-color(t.tone, ink), t.value),
    text(size: 7pt, fill: ink2, t.note),
  ),
)

#let tiles(items) = grid(
  columns: (1fr,) * calc.max(items.len(), 3),
  column-gutter: 6pt,
  ..items.map(tile),
)

#let bar(value, color) = box(
  width: 100%,
  height: 5pt,
  radius: 2.5pt,
  fill: color.lighten(80%),
  box(width: value * 100%, height: 5pt, radius: 2.5pt, fill: color),
)

#let dot(color) = box(move(dy: -0.8pt, circle(radius: 2.8pt, fill: rgb(color))))

#let table-stroke(x, y) = (bottom: if y == 0 { 0.8pt + ink3 } else { 0.4pt + hair })

#let head-cell(h) = text(size: 7pt, weight: 600, fill: ink2, h)

#let empty-note(s) = text(fill: ink3, s.empty)

#let styled(c, t) = if t == "strong" { text(weight: 600, c) } else if t == "muted" { text(fill: ink2, c) } else {
  text(fill: tone-color(t, ink2), c)
}

// ---------- Diagramm ----------

#let legend(c) = {
  set text(size: 7pt, fill: ink2)
  for (i, it) in c.legend.enumerate() {
    if i > 0 { h(12pt) }
    if c.kind == "line" {
      box(move(dy: -2.5pt, line(
        length: 14pt,
        stroke: (paint: rgb(it.color), thickness: 1.6pt, dash: if it.dashed { (3pt, 2pt) } else { none }),
      )))
    } else {
      box(move(dy: 0.5pt, rect(width: 7pt, height: 7pt, radius: 1.5pt, fill: rgb(it.color))))
    }
    h(4pt)
    it.name
  }
}

#let plot(c) = layout(size => {
  let w = size.width
  let h = 48mm
  let lm = 17mm
  let bm = 6mm
  let pw = w - lm
  let ph = h - bm
  let yy(v) = ph * (1 - v / c.max)
  let n = c.xLabels.len()
  let step = if c.kind == "line" { if n > 1 { pw / (n - 1) } else { 0pt } } else { pw / calc.max(n, 1) }
  let xx(j) = if c.kind == "line" { lm + step * j } else { lm + step * (j + 0.5) }
  box(width: w, height: h, {
    for t in c.ticks {
      place(dx: lm, dy: yy(t.value), line(length: pw, stroke: (paint: hair, thickness: if t.value == 0 { 0.8pt } else { 0.4pt })))
      place(dx: 0pt, dy: yy(t.value) - 3.6pt, box(width: lm - 5pt, align(right, text(size: 6.5pt, fill: ink3, t.label))))
    }
    if c.kind == "line" {
      // Vergleichslinie zuerst, damit die Hauptlinie oben liegt
      for i in range(c.series.len()).rev() {
        let s = c.series.at(i)
        let it = c.legend.at(i)
        if s.len() > 1 {
          let pts = s.enumerate().map(((j, v)) => (xx(j), yy(v)))
          place(curve(
            stroke: (
              paint: rgb(it.color),
              thickness: if it.dashed { 1.2pt } else { 2pt },
              dash: if it.dashed { (3pt, 2pt) } else { none },
              join: "round",
              cap: "round",
            ),
            curve.move(pts.first()),
            ..pts.slice(1).map(p => curve.line(p)),
          ))
        }
        if s.len() > 0 and not it.dashed {
          let last = s.len() - 1
          place(dx: xx(last) - 3pt, dy: yy(s.at(last)) - 3pt, circle(radius: 3pt, fill: rgb(it.color), stroke: 1.2pt + white))
        }
      }
    } else {
      let k = c.series.len()
      let gap = 1.2pt
      let bw = (step * 0.7 - gap * (k - 1)) / k
      for j in range(n) {
        for (i, s) in c.series.enumerate() {
          let v = s.at(j, default: 0)
          if v > 0 {
            let y0 = yy(v)
            place(
              dx: lm + step * j + step * 0.15 + (bw + gap) * i,
              dy: y0,
              rect(width: bw, height: ph - y0, fill: rgb(c.legend.at(i).color), radius: (top: 1.5pt)),
            )
          }
        }
      }
    }
    for (j, l) in c.xLabels.enumerate() {
      if l != "" {
        place(dx: xx(j) - 10mm, dy: ph + 3pt, box(width: 20mm, align(center, text(size: 6.5pt, fill: ink3, l))))
      }
    }
  })
})

#let chart(c) = {
  section-title(c.title)
  legend(c)
  v(8pt)
  plot(c)
}

// ---------- Tabellen ----------

#let categories(s) = {
  section-title(s.title)
  if s.rows.len() == 0 { return empty-note(s) }
  let n = s.head.len()
  table(
    columns: (1.5fr, 1fr) + (auto,) * (n - 2),
    align: (x, y) => (if x < 2 { left } else { right }) + horizon,
    stroke: table-stroke,
    inset: (x: 5pt, y: 5.2pt),
    table.header(..s.head.map(head-cell)),
    ..s.rows
      .map(r => (
        [#dot(r.color)#h(5pt)#r.name],
        bar(r.bar, chart1),
        ..r.cells.zip(r.tones).map(((c, t)) => styled(c, t)),
      ))
      .flatten(),
    table.hline(stroke: 0.8pt + ink3),
    table.cell(colspan: 2, text(weight: 700, s.total.at(0))),
    ..s.total.slice(1).map(c => text(weight: 700, c)),
  )
}

#let simple-table(s) = {
  section-title(s.title)
  if s.rows.len() == 0 { return empty-note(s) }
  let footer = if s.total != none {
    (table.hline(stroke: 0.8pt + ink3), ..s.total.map(c => text(weight: 700, c)))
  } else { () }
  table(
    columns: s.widths.map(w => if w == 0 { auto } else { w * 1fr }),
    align: (x, y) => (if s.align.at(x) == "r" { right } else { left }) + horizon,
    stroke: table-stroke,
    inset: (x: 5pt, y: 5.2pt),
    table.header(..s.head.map(head-cell)),
    ..s.rows.flatten(),
    ..footer,
  )
}

#let facts(s) = {
  section-title(s.title)
  tiles(s.items)
}

// ---------- Seite ----------

#grid(
  columns: (auto, 1fr, auto),
  column-gutter: 7pt,
  align: horizon,
  box(width: 18pt, height: 18pt, radius: 4pt, fill: accent, align(center + horizon, text(
    size: 11pt,
    weight: 800,
    fill: col("accentInk"),
    "F",
  ))),
  stack(spacing: 3pt, text(size: 9.5pt, weight: 700, "Finora"), text(size: 6.8pt, fill: ink3, "Finance Tracker")),
  text(size: 7.2pt, fill: ink3, d.generated),
)

#v(18pt)
#stack(
  spacing: 7pt,
  text(size: 21pt, weight: 700, d.title),
  text(size: 12.5pt, weight: 600, fill: accent, d.period),
)

#if d.notes.len() > 0 {
  v(4pt)
  text(size: 7.8pt, fill: ink2, d.notes.join(" · "))
}

#v(10pt)
#tiles(d.tiles)

#if d.chart != none { chart(d.chart) }

#for s in d.sections {
  if s.kind == "categories" { categories(s) } else if s.kind == "table" { simple-table(s) } else { facts(s) }
}
