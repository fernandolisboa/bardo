# Interface styles: screens

The screens the interface styles spec (`docs/spec/interface-styles.md`) was designed with: the title bar and its Appearance panel, then the Overview and the Scenes stage of a video in each of the three styles, at 1280 × 800, comfortable density and 100% size. Labels are in pt-BR, as the user sees them, with the en-US label in parentheses where it helps. Sizes are in px and are the spec's starting values.

The sample project has two channels and three videos in progress; the open video is an upright short of five scenes, one with a new picture waiting for review.

The screens as they were built are in the contact sheets of `docs/design/styles/` ([README](styles/README.md)): every place in each style in Paper and Graphite, pt-BR and en-US, and a few places across the ten themes. Where the build differs from the drawings below, each style's *As built* says how and why. The sheets of the interface before this work (Workspace and Studio), which the spec's audit refers to, are in `docs/design/earlier/`.

## Reading these screens

Every style shows the same parts, built by the screen, under the same labels. The parts are listed once below; each style's section then says only where they go and how they are drawn. Where a style folds a part away (behind a disclosure or the *more* menu), it says so.

**Overview**

- Header: the title *Visão geral*, the facts "3 vídeos em andamento · 5 ideias esperando", the help button, *Novo vídeo* (New video).
- *Retomar* (Resume), the video touched last: its miniature, title, facts ("Space Archives · Short 9:16 · editado há 1 min"), its stages with the one it is at, the fact "1 de 4 redes pronta", the screen's primary action (its next step, *Exportar para as redes*) and a quiet *Abrir vídeo*.
- *Também em andamento* (Also in progress): per video its miniature, title, channel, stage and state ("Narração · ainda não gravada"), and its next step as a quiet action with its estimate ("Gravar a narração ~US$ 0,01").
- *Ideias*: "2 temas sem ranking", "3 esperando aprovação", the link *Abrir Ideias*.
- *Gasto em dezembro* (Spending in December): the amount, a bar in the warning tone at 86% with "86% dos orçamentos do mês", one line per provider.
- *Canais*: per channel its name, language, country and default narrator.

**Scenes stage**

- Header: *Vídeos* as the way back, the video's title, the facts "Short 9:16 · 45–60 s · Archivist · US$ 0,17 de 5,00", the help button, the *more* menu.
- Stage strip: Roteiro, Narração, Cenas, Clipes, Edição, Render, Publicação, each with its mark and at most one fact ("48 palavras", "0:24", "1 para revisar", "0 de 5").
- Toolbar: the filter *Todas 5* / *Para revisar 1*, the view switch (table, gallery, reading), the next stage's estimate as a fact ("5 clipes: ~US$ 1,25"), *Planejar de novo* (Plan again).
- Notice: "2 cenas mostram um rosto ou objeto de uma versão antiga." with the quiet action *Redesenhar as 2 ~US$ 0,30*.
- The scenes: per scene its number, miniature, narration, picture's prompt, time span, facts (image, clip, model, cost) and state (*Pronta*, or the info dot and *Revisar*).
- The picked scene (scene 4): *Cena 4* and its time; the current picture and the new one, each under its label (*Atual*; *Nova, para revisar*); the primary *Usar a nova* and a secondary *Manter a atual*; *Narração*; *Prompt da imagem*; the facts *Lugar* and *Clipe*, each with a quiet action (*Ver no Mundo*, *Trocar*); *Ajustar com IA*; *Detalhes da geração*.

## 1. The title bar

One row, 32 high as today, the same in every style, drawn in the theme (the editor's palette over the editor):

- the Bardo mark, `/`, the project switcher (the project's color, its name);
- centered, *Buscar ou ir para…* (Search or go to…), a field 340 wide with `Ctrl K` at its right end;
- right of it, the **Aparência** (Appearance) button: a half-filled circle, the word and a chevron;
- at the right, the jobs line ("Nenhuma tarefa em andamento", no job running) and the window buttons.

Under 960 px of window the field and the Appearance button show their icons only, and the jobs line goes to the navigation's Jobs entry.

As built (#404, #407, #408): the field is 340 wide and narrows down to 160 as the bar gets short; clicking it, or Ctrl K anywhere, opens the command palette (560 wide) under it. The title bar is 32 high at 100% and grows with the interface size like everything else.

## 2. The Appearance panel

A popover under the Appearance button, on the overlay level, 436 wide:

- **Estilo da interface** (Interface style), as a caption, over a card per style, side by side: Bancada, Palco, Caderno. Each card is a small drawing of the arrangement (a sidebar and rows; a rail, a large picture and two cards; lines of text) over its name. The chosen card has the selection's edge and its name in semibold.
- **Modo** (Mode): a segmented control *Claro* (Light), *Escuro* (Dark), *Windows*.
- **Tema** (Theme): a select with the theme of the mode showing ("Grafite", "Papel").
- **Destaque** (Accent): *Automático* and *Do projeto* (the open project's) as two small buttons, then eight round swatches, 20 across, each with its name on hover and focus; the chosen one has a ring. Under a terminal or high contrast theme, the theme's accent alone and the line "Este tema traz o próprio destaque" (This theme brings its own accent).
- **Densidade** (Density): a segmented control *Compacta*, *Confortável*, *Espaçosa*.
- a rule, then the link *Todas as opções em Configurações › Aparência* (All options in Settings › Appearance).

Rows two to five have their label in a column 84 wide at the left. Every choice applies at once; the panel stays open. Over the editor, a line at the top says "O editor mantém a própria aparência" (The editor keeps its own look).

As built (#404, #408): the panel is as drawn. The theme's select picks the theme of the mode showing, and the rest of the choices (among them the theme of the other mode, the interface size, the sidebar and the start screen) are in Settings › Appearance, which the link opens.

## 3. Bancada

Drawn here in a dark base theme. Panels differ from the ground by tone; hairlines separate rows and panels; corners 5 (controls) and 8 (panels). Geist 13; figures, times and prices in Geist with figures of one width (*Geist Tabular*, #644).

### Overview

- **Sidebar**, 204 wide, a panel with a hairline at its right: the caption *PROJETO*, then rows 30 high, each an icon, the label and, at the right in the figures family, a count where there is one (Ideias 5, Vídeos 3): Visão geral, Ideias, Vídeos, Mundo, Narradores, Produtos, Modelos, Canais e contas, Desempenho; a hairline; Biblioteca global; pinned at the bottom Tarefas, Custos (with the month's spending), Guia, Configurações. The current place has the selection's tint and semibold text.
- **Header**, 48 high: the title (18, semibold), the facts beside it, and at the right the help button (28 square) and *Novo vídeo* as a secondary button.
- **Content**, padded 16, with the aside (288) at its right.
  - *Retomar*, a panel: the miniature's slot (256 × 144, the upright picture whole and centered in it); beside it the caption *RETOMAR*, the title as display (24), the facts, a line of seven segments with the stage names under them (the one the video is at in the text color), then the primary button, the quiet *Abrir vídeo* and, at the right, the fact.
  - *Também em andamento*, a panel that is a table: a caption row (the title, *Etapa*, *Próximo passo*), then one row per video, 64 high: the miniature's slot (96 × 54), the title over its channel, seven small segments over the state, and the next step.
  - *Ideias*, one row: the caption, the two figures with their facts, the link.
- **Aside**: *Gasto em dezembro* (the amount as display in the figures family, the bar, the line, then the providers with their amounts at the right) and *Canais*, each a panel.

### Scenes stage

- **Header**, 48 high, with the facts in the figures family.
- **Stage strip**, 44 high, a panel. The stage on screen has the selection's tint, semibold text and a 2 px line in the accent under it.
- **Toolbar**, 44 high: the filter as a segmented control at the left; the view switch, the estimate and *Planejar de novo* (secondary) at the right.
- **Notice**, one line in a panel.
- **Table** (the default view): a caption row (#, *Quadro*, *Narração e imagem*, *Tempo*, *Estado*), then one row per scene, 64 high: the number, the miniature in the video's shape and 54 high, the narration over the prompt on one line, the time span in the figures family, the facts as columns while the width allows (*Modelo*, *Custo* first to leave), the state. The picked row is raised. With no notice, the table starts 168 px from the top of the window.
- **Inspector**, 372 wide, a panel with a hairline at its left: the heading and time; the two pictures side by side; the two buttons; a hairline; *Narração*; *Prompt da imagem* in a field; *Lugar* and *Clipe*; at the foot *Ajustar com IA* and *Detalhes da geração*.

### As built (#395 to #402)

Where the build differs from the drawing above, and why:

- The sidebar is 204 wide, or as wide as its longest entry needs in the theme's font (about 220 in a terminal theme, 226 in a high contrast one, in en-US), so no entry is cut.
- Between 960 and 1200 px of window the aside goes under the content and the inspector narrows to 320. Under 960 the sidebar is a rail 48 wide with each entry's name in its tooltip, and the inspector lies over the right side of the table with a close button; the jobs line leaves the title bar.
- A screen with tabs shows them as a row 36 high under the header.

## 4. Palco

Drawn here in a dark base theme, the ground tinted with the accent, which is the open project's color. Nothing has a hairline: cards are one tone above the ground (and, in a light theme, float on it with a soft shadow); corners 10 to 18; buttons fully round. Barlow 14; title and display in Barlow Condensed.

### Overview

- **Navigation**: a floating card 212 wide, set in from the window's edges, under the title bar: the project (its initial on a square in its color, its name, "2 canais"), then rows 36 high with an icon, a label and a count; the current one on the selection's tint with its text in the accent; Tarefas, Custos (with the month's spending), Guia and Configurações at the bottom.
- **Header**, 56 high, on the ground: the title (30, condensed), the facts, a round help button and *Novo vídeo*.
- *Retomar*, a card 296 high: at the left the caption, the title as display (40, condensed), the facts, seven thick segments and "Etapa 7 de 7 · Publicação", the fact, then the primary button and *Abrir vídeo*, 40 high; the video's picture fills the card's right side, whole.
- *Também em andamento*: one card per video side by side, each a miniature's slot (152 × 86), the title as heading (22, condensed), a line ("Vozes do Mar · Narração · ainda não gravada") and the next step.
- **Below**, three cards in place of an aside: *Ideias* (the figure 5 as display, the two facts, the link), *Gasto em dezembro* (the amount as display, the bar and its line; the providers behind *Ver por provedor*, See by provider) and *Canais*.

### Scenes stage

- **Header**, as on the Overview, with the way back before the title.
- **Stage strip**, 48 high: seven round buttons 36 high in a row, the one on screen on the selection's tint; at their right, in the same row, the toolbar: the filter and the view switch as round segmented controls, the estimate, *Planejar de novo*.
- **Gallery** (the default view): one upright miniature per scene, 222 high, wrapping into rows, each over a caption line ("Cena 1", "0:00–0:10") and the narration; the prompt shows in the inspector. The picked scene has the selection's ring; the scene to review has the info dot and *Revisar* in place of its time.
- **Under it**, the notice as a card with its action.
- **Inspector**: a floating card 330 wide: the heading (22, condensed) and time; the two pictures side by side, upright, 246 high; the two buttons, 40 high; *Narração*; *Prompt da imagem*; *Lugar* and *Clipe*; *Ajustar com IA*; *Detalhes da geração* folded at the foot.

### As built (#405)

Where the build differs from the drawing above, and why (the spec's *The three styles* has the whole list):

- The ground is tinted 5% in a light theme and 10% in a dark one, and never brighter than the theme's own ground, so text keeps its contrast.
- The navigation's card starts at its first section: the project is named in the title bar's switcher.
- The featured video's picture is at the card's left, 216 high, and goes over the rest in a narrow window; the other videos are cards as wide as their picture (124 high).
- The aside's parts go under the content as they are; the providers stay listed.
- The notices stay over the gallery, in sight before the first scene.
- Beside the toolbar's filter and view switch at 1000 px, the stage on screen keeps its name and the other stages show as their marks, each with its name in its tooltip. Under 960 px the toolbar is a bar of its own under the strip.

## 5. Caderno

Drawn here in a light base theme. No panels and no cards: the ground everywhere, thin rules, white space. Instrument Sans 15; the hierarchy comes from type alone.

### Overview

- **Navigation**: a column 236 wide with no icons and no ground: the project (a dot in its color, its name as heading), then rows 32 high, the current one in semibold with a small dot in the accent, counts at the right in the caption size; a rule; Biblioteca global; at the bottom, in the caption size, Tarefas, Custos (with the month's spending), Guia, Configurações.
- **Header**, 56 high: the title (28), the facts in the caption size on the same line, and at the right the help button and *Novo vídeo* as text buttons.
- **Content**, a column 680 wide: the caption *Retomar*; the video with a miniature's slot (208 × 117), its title as display (34), the facts, its stages as a line of text with the one it is at in semibold, the fact, the primary button and the quiet *Abrir vídeo*; then, between rules, *Também em andamento*: each video a miniature's slot (96 × 54), its title as heading (18), one line and its next step; the caption *Ideias* with its two facts and the link.
- **Aside**, 240 wide, text only: *Gasto em dezembro* (the amount as display, a thin bar, the line, the providers), *Canais*.

### Scenes stage

- **Header**, as on the Overview, with the way back before the title.
- **Stage strip**, 44 high: the seven names as text between two rules, each after its mark, the one on screen in semibold with a line in the accent under it.
- **Toolbar**, 40 high: the filter and the view switch as text choices, the estimate, *Planejar de novo*.
- **Reading view** (the default), a column 680 wide: the notice as a line with its action; then the scenes as rows between rules, 64 high: the number and the time span in a column 74 wide, the narration over the prompt, the state, and the miniature at the right, in the video's shape and 54 high.
- **The open scene** sits in the list where its row was, on a wash with corners 12, and holds what the inspector holds: the heading and time, the state, the two pictures side by side (upright, 200 high) with their labels, the two buttons, *Prompt da imagem*, *Lugar* and *Clipe*, *Ajustar com IA*, and *Detalhes da geração* folded. Picking another row closes it and opens that one. No inspector shows in this view.

### As built (#406)

Where the build differs from the drawing above, and why (the spec's *The three styles* has the whole list):

- The navigation names no project (the title bar's switcher does), as in Palco; its sections keep their small captions.
- Collapsed, the navigation is a strip 48 wide that holds only the menu button, in line with the header: every screen has it, the editor's too.
- The header is 52 high, not 56, so the scenes start within 180 px of the window's top at 1000 × 700; it is every style's header, with its buttons as the kit draws them.
- The stage on screen keeps the selection's tint under its name, as the kit draws a stage in every cornered style.
- A row of the reading view shows two lines of narration, so it is as high as its text needs and never under 64; the miniature is 54 high in the video's shape.
- The open scene gives an upright video's pictures a column 296 wide beside the other sections (two pictures side by side stand about 250 high, not 200: their size is the screen's); a wide video's sections are one column.
- The Overview's aside keeps its parts as they are, under rules; the providers stay listed.
- A table of videos shows as rows between rules; the column names are not drawn.
