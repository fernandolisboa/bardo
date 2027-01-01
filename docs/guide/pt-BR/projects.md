---
id: projects
title: Vídeos e etapas
group: production
place: videos
tour: projects
---

# Vídeos e etapas

Um projeto de vídeo é um vídeo no caminho entre uma ideia aprovada e uma publicação. [Vídeos](bardo:go/videos) começa na lista dos vídeos do projeto aberto; um vídeo aberto mostra quem narra, as etapas do roteiro à publicação e quanto ele já custou. Aprovar uma ideia em [Ideias](themes-ranking.md#review) começa um projeto, e aprovar um [ângulo de anúncio](products.md#angle-review) em Produtos começa um projeto de anúncio. [Mostre a tela para mim](bardo:tour/projects).

<a id="list"></a>
## A lista de vídeos

Vídeos começa na lista ([mostre para mim](bardo:show/videos#listed-videos)): todos os vídeos do projeto aberto, de todos os canais, do mais novo ao mais antigo. Cada linha traz a [miniatura](overview.md#miniatures) do vídeo, o título, o canal e o formato (um anúncio e um conceito levam uma marca), uma linha com as etapas e poucas palavras sobre a que espera, e o próximo passo. Um clique na linha abre o vídeo onde você o deixou; o botão da linha, **Continuar** ou **Abrir**, vai direto à etapa do próximo passo, com o custo de um passo pago ao lado. Numa janela a partir de 1600 px de largura as linhas são cartões, como sempre são no [estilo](settings.md#interface-style) Palco.

O que está publicado fica à parte, em **Publicados**: um cartão menor para cada vídeo, com a imagem, o dia em que a primeira publicação foi ao ar e as visualizações, depois de [sincronizadas](metrics-sync.md). Um vídeo com uma publicação ainda a caminho ou esperando a hora fica com os outros.

**Novo vídeo** ([mostre para mim](bardo:show/videos#new-video)), no alto, abre Ideias, onde um vídeo começa: aprove uma ideia ou digite a sua. Com um canal escolhido acima da lista, abre nas ideias desse canal. Quando mais de um canal tem vídeos aqui, a escolha acima da lista mostra **Todos os canais** ou um deles.

As linhas aparecem de uma vez, e as etapas e a miniatura de cada uma vão sendo preenchidas conforme o Bardo as lê, então uma lista longa rola enquanto elas chegam. **Mostrar arquivados**, no menu **⋯**, lista os vídeos arquivados no lugar.

Com um vídeo aberto, a seta antes do nome dele ([mostre para mim](bardo:show/videos#video-list)) traz a lista de volta, e **Vídeos** na navegação também, enquanto a tela está nela. Vindo de outra tela, Vídeos mostra o que você deixou: a lista ou o vídeo que estava aberto.

<a id="switch"></a>
## Escolher um projeto

O nome do projeto abre a tela, com um menu ao lado que lista os outros projetos do canal; escolha um para trocar. Um projeto de anúncio aparece marcado como **Anúncio** nesse menu, e os fatos ao lado do nome dele dizem **Anúncio de** e o produto que ele anuncia, logo depois do canal. Um anúncio cujo produto era uma *ideia* quando o projeto começou é um conceito: ele aparece marcado como **Conceito** nesse menu e ao lado do nome, e continua com essa marca mesmo que o produto mude de tipo depois ([Uma imagem de conceito para uma ideia](products.md#concept)). Abaixo dos projetos do canal, o menu tem uma linha para cada outro canal, **Vídeos de** e o nome dele, que abre o vídeo mais novo de lá. **Mostrar pasta**, no menu **⋯** à direita, abre a pasta do vídeo no Explorer, onde ficam a narração, as imagens, os clipes e os renders ([A pasta de um projeto](storage.md#project-folder)).

<a id="archive"></a>
## Arquivar ou excluir um vídeo

No menu **⋯** à direita, **Arquivar…** guarda o vídeo aberto: ele sai da lista e fica só para leitura, então nenhuma tarefa dele roda e nada dele é publicado, enquanto as publicações dele continuam sincronizando as métricas ([Sincronização de métricas](metrics-sync.md)). **Mostrar arquivados**, no mesmo menu, lista no lugar os vídeos arquivados do canal, cada um marcado como **Arquivado**; **Desarquivar**, no mesmo menu, traz o aberto de volta.

**Excluir…**, também no menu **⋯**, pede que você digite o nome do vídeo. Os registros dele saem do Bardo e a pasta vai para a Lixeira, a menos que o diálogo diga que ela será excluída de vez: uma pasta num drive removível ou de rede, ou maior do que a Lixeira desse drive comporta, pula a Lixeira. **Excluir de vez** pula a Lixeira de propósito. A ideia dele volta a aprovada em [Ideias](themes-ranking.md#restart) e pode começar outro vídeo. Nada é excluído nas redes, a primeira semana dele sai do desempenho passado do canal, e [Custos](costs.md#deleted) guarda o nome dele.

Nenhum dos dois é possível enquanto algo está pendente, e o diálogo lista o que resolver antes:

- uma publicação esperando o horário no Bardo ([agendamento](uploading.md)),
- uma publicação esperando na rede para ficar pública mais tarde,
- uma tarefa do vídeo, na fila ou em andamento ([Tarefas](jobs.md)).

<a id="settings"></a>
## As configurações do vídeo

Ao lado do nome do projeto, os fatos do cabeçalho resumem o que o vídeo é e como ele é feito: o canal, quem narra, [quem aparece](scenes.md#who-appears), o formato e quanto o vídeo inteiro vai custar diante do teto (com marca e cor de alerta quando passa dele), depois o modo, a duração e o estilo visual. Passe o mouse sobre um fato para ver qual configuração ele é. Os fatos que não cabem esperam atrás de **+N**: passe o mouse sobre ele para ler. Cada valor é o do próprio vídeo ou, se ele não escolheu, o do canal.

**Editar**, o lápis depois dos fatos, abre as configurações numa janela por cima da tela, e um clique em qualquer fato também. **Vídeo** diz em que canal o vídeo está, cujas configurações ele segue onde você não escolhe nenhuma (um vídeo fica no canal dele), e tem o [narrador](#narrator), o [formato](#format), a [duração](#length) e o [estilo visual](#style), depois vêm os [modelos](#models) e o [Estilo deste vídeo](#learned-style); **Produção e gasto** tem o [modo](#mode), o [teto](#mode) e quanto o vídeo inteiro vai custar. Cada configuração tem o rótulo em cima; o que explica o narrador, o formato, a duração ou o estilo visual aparece embaixo dos quatro enquanto você está nesse campo, com **Mais no guia**, e o modo mantém o seu ⓘ, porque define quanto o vídeo custa. Os fatos acompanham cada mudança; **Fechar** ou Esc fecham a janela, e ela também fecha quando você troca de vídeo, vai para outra tela ou começa um tour.

O que o teto tem a dizer e precisa de você (o teto padrão oferecido a um vídeo antigo, um vídeo acima do teto) aparece como aviso sobre a etapa, em qualquer etapa aberta.

<a id="narrator"></a>
## O narrador

O narrador lê a narração do vídeo, e o tom e o estilo de roteiro dele dão forma ao roteiro que o modelo de texto escreve. Um projeto usa o narrador padrão do canal até você escolher outro em **Narrador**, só para este vídeo. Mude o padrão do canal em [Canais](bardo:go/channels); crie e ajuste narradores em [Narradores](personas.md).

<a id="format"></a>
## Short ou longo

**Formato**, nas configurações do vídeo, diz se este vídeo é um Short (vertical, menos de um minuto) ou um vídeo longo (16:9, de 8 a 10 minutos). **Do canal** segue o [formato do vídeo](channels.md#format) do canal; escolha **Short** ou **Longo** para fazer só este vídeo do outro tipo.

O formato vale para o que for feito depois: o tamanho do próximo roteiro e [como ele é construído](script.md#shape), o formato das próximas imagens e clipes das cenas, um corte novo no editor e o [preset de render](render.md#targets) do YouTube. O que já foi feito mantém o formato, então, depois de trocar, escreva o roteiro de novo e desenhe as cenas de novo para ter um vídeo coerente.

<a id="length"></a>
## Quanto tempo dura

**Duração**, ao lado do formato, diz quanto dura o roteiro deste vídeo. **Do formato** mantém a duração do formato: 45 a 60 segundos num Short, 8 a 10 minutos num vídeo longo. Escolha **15 segundos**, **30 segundos**, **1 minuto** ou **3 minutos** só para este vídeo. Quinze segundos são de 30 a 38 palavras, e toda rede aceita. Toda duração fica abaixo de 3:00, o máximo que Shorts do YouTube e Reels do Instagram aceitam, então um Short de 3 minutos continua sendo publicado como Short (o roteiro mira uns 2:40 para sobrar folga); o X aceita só 2:20, então um vídeo de 3 minutos fica bloqueado para o X; um vídeo longo de 3 minutos é um vídeo 16:9 curto para o YouTube.

A duração só define quanto dura o próximo roteiro, faz com que ele seja [construído como um Short](script.md#shape) e entra na [estimativa do vídeo inteiro](#mode) enquanto não existe roteiro; o formato continua definindo a forma das imagens, o corte e o [preset de render](render.md#targets). Um roteiro já escrito mantém a duração dele: escreva de novo depois de trocar. O roteiro de um [anúncio](brief.md) mira 2 segundos a menos que a duração, para o vídeo terminar no tempo. A narração dura o que o roteiro leva para ser lido, então confira a duração dela na etapa Narração antes de seguir.

<a id="style"></a>
## Como é desenhado

**Estilo visual**, ao lado da duração, diz como as imagens deste vídeo são desenhadas, a menos que o estilo aprendido dele tenha o [Visual](styles.md#learned-look) ligado: o resumo então mostra o visual aprendido. **Do canal** segue o [estilo visual](channels.md#style) do canal; escolha qualquer um dos 26 estilos, ou **Pelas notas do canal**, só para este vídeo. O menu filtra enquanto você digita.

O estilo vale para o que for desenhado a seguir: o próximo plano de cenas, as próximas imagens de cena, retratos do elenco e fundo de miniatura. Nada do que já foi desenhado muda, e trocar não custa nada. Quando o vídeo tem imagens em outro estilo, a etapa [Cenas](scenes.md#style) diz quantas são e oferece desenhá-las de novo. Uma [versão](script.md#versions) em outro idioma começa no estilo do vídeo de onde veio, seja qual for o do canal dela, para as imagens que ela traz continuarem combinando.

<a id="models"></a>
## Modelos

**Modelos de IA**, nas configurações do vídeo, diz com o que este vídeo é feito:

- **Texto**: o modelo que escreve o roteiro, o plano de cenas, os prompts, os títulos e as descrições e responde no chat da cena.
- **Revisão por IA**: o modelo que confere o roteiro, as afirmações do anúncio e a mídia encontrada ([Revisão por IA](ai-providers.md#checks)). **O mesmo que escreve** é uma escolha própria aqui.
- **Imagens**: o modelo que desenha as cenas, o elenco e o fundo da miniatura.
- **Clipes**: o modelo que anima as cenas, um passo de cada vez, como em [Canais](channels.md#model-picker).
- **Guias de movimento**: o renderizador que desenha os [guias de movimento](motion-guide-settings.md#default) dele.

Cada um começa em **(padrão)**: o vídeo segue o [canal](channels.md#defaults), e o canal segue as [Configurações](ai-providers.md). Escolha outro e ele vale só para este vídeo; a primeira opção do menu volta a seguir. Toda opção mostra o preço: de um roteiro, da conferência de um roteiro, de uma imagem, de um clipe de 5 segundos. Só dá para escolher um modelo com a chave salva ou com o plano conectado. Os modelos que um vídeo escolheu para si entram nos fatos ao lado do nome dele.

O modelo de clipes do próprio vídeo vem antes do que o [modo](#mode) dele usa, e o modo continua dizendo quais cenas são animadas; uma cena que escolheu o seu modelo em [Clipes](clips.md#model) fica com ele. Quanto o vídeo inteiro vai custar, em cada modo, é calculado com os modelos escolhidos aqui.

Uma mudança vale para o que o vídeo fizer dali em diante. O que já está feito fica, e as imagens e os clipes que já estão na fila também; uma tarefa de texto lê a escolha quando começa. O Bardo nunca troca de modelo sozinho: se a chave do modelo escolhido sumiu, a tarefa para e diz qual salvar.

Para fazer todo vídeo com os modelos do canal, deixe **Modelos de IA de cada vídeo** em **Sempre os do canal** em [Configurações › Quem faz o trabalho](ai-providers.md#per-video). Os [cortes](highlights.md) que viram vídeo seguem o canal deles.

Abaixo dos modelos, **Revisões que começam sozinhas** diz quais [revisões por IA do seu trabalho](ai-reviews.md#by-itself) vêm depois do que é feito para este vídeo: cada uma segue o canal, ou fica ligada ou desligada só para este vídeo.

<a id="learned-style"></a>
## Estilo deste vídeo

**Estilo deste vídeo**, nas configurações, é o [estilo aprendido](styles.md#in-use) com que o vídeo é feito. Uma linha diz o que está em uso; **Alterar** abre a escolha:

- **Seguir o canal** usa o [estilo padrão](channels.md#default-style) do canal como ele estiver a cada etapa. Todo vídeo começa assim.
- Um estilo aprendido que você escolher passa a ser o estilo próprio do vídeo, seja qual for o do canal.
- **Sem estilo** não usa nenhum, seja qual for o do canal.

**Seções em uso** lista Visual, Roteiro, Ritmo, Música e Narração com o texto do estilo e para onde cada uma vai. **Visual** mostra a linha de renderização e as notas de enquadramento: ligado, as imagens do vídeo são desenhadas no [visual aprendido](styles.md#learned-look) do estilo em vez do estilo visual acima, que continua salvo para quando ele for desligado. Antes de salvar uma mudança de visual, uma nota diz quantos vídeos têm imagens nele. Mexa em uma chave num vídeo que segue o canal e ele passa a ter estilo próprio, a partir do estilo do canal. **Salvar** guarda a escolha; **Cancelar** descarta a que não foi salva.

Abaixo das seções, os [ajustes sugeridos](styles.md#apply) do estilo aparecem como o vídeo tem agora e como são sugeridos. **Aplicar a este vídeo** define o formato do vídeo e dá a ele legendas, cor da palavra falada, transição e movimento próprios, com que o próximo corte bruto começa; o canal e os outros vídeos dele não mudam. Um corte já montado não muda, e uma nota avisa. Enquanto o vídeo tem ajustes próprios, **Seguir o canal de novo** os devolve ao canal.

Mudar não custa nada e não altera nada já feito: o próximo roteiro, plano de cenas e prompt de música seguem a escolha. Um [vídeo avulso](#loose-videos) escolhe entre os estilos globais ou nenhum, e mantém a escolha quando entra num projeto. Uma [versão](script.md#versions) em outro idioma começa com o estilo que a origem usava, como estilo próprio; o roteiro dela é adaptado do roteiro da origem, então Roteiro e Narração não atuam nela. Um [anúncio](brief.md) ainda não usa estilo aprendido.

<a id="graphics"></a>
## Grafismo

**Grafismo**, nas configurações, é como as [cenas compostas](scenes.md#composed) do vídeo são desenhadas. O vídeo de um canal segue o [grafismo do canal](channels.md#graphics), e diz isso. Um [vídeo avulso](#loose-videos) tem o seu, com os mesmos campos e o mesmo exemplo do canal: **Salvar grafismo** o guarda e compõe as cenas de novo, de graça, depois de dizer quantas são. **Propor cenas livres** também fica ali, desligado até você ligar, com o máximo que uma [cena livre](scenes.md#custom) custa, e **Propor mapas em relevo** também ([Mapas em relevo](scenes.md#3d-map)). O vídeo mantém o seu quando entra num projeto.

Depois que um vídeo com cenas compostas é exportado, enviado ou ligado à publicação dele, ele mantém o grafismo com que saiu: **Grafismo mantido de quando o vídeo saiu**. **Voltar a seguir o canal** (**Voltar aos ajustes do vídeo**, quando o vídeo tem o seu) descarta essa cópia; a linha ao lado diz quantas cenas são compostas de novo.

<a id="mode"></a>
## Como é produzido, e quanto vai custar

**Modo**, em **Produção e gasto**, diz como este vídeo é feito: quais cenas viram clipes de IA e com qual modelo. As outras cenas ficam em imagens paradas, com o [movimento nas imagens](channels.md#defaults) do canal.

- **Econômico**: imagens com movimento, sem clipes de IA. O mais barato.
- **Gancho animado**: imagens com movimento, e as cenas que começam nos primeiros 10 segundos animadas pelo Kling 3.0 em 1080p, para prender quem assiste. Canais novos começam assim. Um vídeo começado antes de o Kling 3.0 assumir o gancho [continua com o Kling 2.6](#hook-before).
- **Tudo animado**: todas as cenas animadas pelo Kling 2.6 em 720p.
- **Tudo animado, premium**: todas as cenas animadas pelo Kling 3.0 em 1080p.
- **Tudo animado, modelo do canal**: todas as cenas animadas pelo [modelo de vídeo](channels.md#defaults) do canal, como fazem os canais criados antes dos modos.

Um modelo de clipes escolhido para este vídeo em [Modelos](#models) anima essas cenas no lugar do que o modo usa.

**Do canal** segue o [modo de produção](channels.md#production) do canal. Cada opção do menu mostra quanto o vídeo inteiro custaria naquele modo, e a linha embaixo mostra o total do modo escolhido, quanto já foi gasto e, quando o modo precisa de uma chave que você não salvou, qual é a que falta. A estimativa soma o que falta fazer (roteiro, narração, plano de cenas, imagens e retratos, e os clipes que o modo faz) pela [tabela de preços](bardo:go/costs), então ela cai conforme o vídeo é feito. Antes de existir roteiro, ela supõe a [duração](#length) do vídeo, ou um minuto para um Short e oito para um vídeo longo; depois, quanto o roteiro dura lido. Com a tabela de preços que vem com o Bardo, um Short inteiro custa cerca de US$ 1,25 no Econômico, US$ 2,60 com o gancho animado, US$ 3,80 tudo animado e US$ 8 no premium; um vídeo longo, cerca de US$ 6, US$ 7, US$ 23 e US$ 60. Um vídeo de 30 segundos custa cerca de US$ 0,90 no Econômico e US$ 2,25 com o gancho animado; um de 3 minutos, cerca de US$ 2,60 e US$ 3,95. O gancho animado é cerca de US$ 1,10 a 1,40 disso: o Kling 3.0 faz clipes de qualquer número inteiro de segundos, de 3 a 15, então cada cena paga pela duração dela, e uma cena de menos de 3 segundos paga por 3. O Kling 2.6 faz clipes de 5 ou 10 segundos, então uma cena de 6 segundos paga por 5, [em câmera lenta](clips.md#stretch), e uma de 8 paga por 10. Num vídeo de 15 segundos o gancho é quase tudo, e pode custar mais que o tudo animado, cujo modelo é mais barato. Quando o canal faz [primeiro um rascunho](channels.md#clip-drafts), cada clipe que falta conta como o rascunho em 480p mais a versão final, e um rascunho já feito conta a final que ainda deve enquanto o modelo puder fazê-la.

Um modo cujos clipes precisam de uma chave que você não salvou avisa no menu: os modos do Kling precisam de uma chave Kling em [Configurações › Chaves e planos](bardo:go/settings/keys). Trocar o modo vale para o que for animado depois: na etapa Clipes, **Animar cenas sem clipe** (ou **Animar o gancho**) anima só as cenas que o modo anima, clipes já feitos ficam, e qualquer cena ainda pode ser animada à mão com qualquer modelo.

**Teto** é quanto este vídeo pode custar antes de o Bardo perguntar. Um vídeo novo começa com o padrão do seu formato, US$ 5 para um Short e US$ 20 para um vídeo longo, marcado como **Padrão**; um vídeo no padrão acompanha o seu formato, então um que vira Short passa a ter o padrão de Short. Digite outro valor e clique em **Salvar** para ter um teto seu, ou esvazie o campo e salve para não ter teto; **Usar o padrão** traz o padrão de volta. Um vídeo começado antes dos tetos padrão não tem teto, e recebe a oferta do padrão uma vez: **Usar** o padrão, ou **Continuar sem teto**. Um passo pago do vídeo (roteiro, narração, imagens, clipes, takes) que levaria o gasto além do teto pergunta antes, com quanto o passo soma e, fora ele, quanto o que falta do vídeo custaria no modo dele; em Cenas e Clipes a pergunta diz qual é o passo e a cena. **Continuar mesmo assim** segue. Um passo que não soma nada, como um escrito no [seu plano Claude](claude-plan.md), não pergunta por causa do teto. Um passo de preço desconhecido pergunta, com teto ou sem, e diz qual modelo está sem [tarifa](costs.md#rates). Um clipe conta para o teto assim que o provedor o aceita; o resto do que uma tarefa em andamento faz conta quando ela termina, então iniciar várias tarefas ao mesmo tempo pode passar dele.

<a id="hook-before"></a>
## Um vídeo de antes do Kling 3.0

Um vídeo começado quando o **Gancho animado** ainda usava o Kling 2.6 em 720p continua com ele: a descrição e o preço do modo dizem isso, e uma nota embaixo do modo diz quanto o vídeo inteiro custaria com o modelo novo. **Usar o Kling 3.0 em 1080p** passa o vídeo para ele. Clipes já feitos ficam como estão. Para voltar, escolha o Kling 2.6 em 720p em [Modelos](#models).

<a id="stages"></a>
## As etapas

As etapas ficam no topo, numa faixa, em ordem: [Roteiro](script.md), [Narração](narration.md), [Cenas](scenes.md), [Clipes](clips.md), [Edição](editor.md), [Render](render.md) e Publicação. Escolha uma para abri-la; Edição abre o editor. Antes de todas, um vídeo narrado ou avulso tem o [Dossiê](dossier.md), o que se sabe sobre o assunto: ele é opcional, mostra **Opcional** até você começar um, e o vídeo continua abrindo no Roteiro. Um projeto de anúncio tem ali o [Briefing](brief.md): o que este vídeo diz sobre o produto. Cada etapa tem uma marca antes do nome, e o fato depois do nome diz como ela está. Um visto é uma etapa pronta, um anel girando uma que está gerando, um ponto uma que precisa de você (uma versão para revisar, algo desatualizado), um círculo pela metade uma feita em parte, um círculo vazio uma aberta e não começada, um cadeado uma que espera uma etapa anterior, e um traço uma opcional não começada. Numa janela estreita, as etapas longe da aberta ficam só com a marca, depois com a marca e o nome; passe o mouse sobre uma para ler o resto:

- Quando está pronta, o que ela tem: as palavras do roteiro, a duração da narração, as imagens ou clipes feitos.
- **Gerando…** enquanto uma tarefa dela roda. Acompanhe em [Tarefas](bardo:go/jobs).
- **… para revisar** quando uma nova versão espera ao lado da atual.
- **Desatualizada** quando uma etapa anterior mudou depois que ela foi feita.
- **Depois do …** ou **Depois da …** quando ela está bloqueada (abaixo).
- **não salvo**, no lugar do que está acima, enquanto ela tem texto que você digitou e não salvou ([abaixo](#unsaved)). Onde uma janela estreita não tem espaço para as palavras, a etapa mostra um lápis.

**Adiantar…**, no cabeçalho, dá os próximos passos sozinho até uma etapa que você escolhe, e diz sob as etapas em que ponto está ([Adiantar](run-ahead.md)). O que ele fez e você ainda não olhou aparece depois do estado da etapa como **Não vistos**.

<a id="unlock"></a>
## Como uma etapa se abre

Cada etapa trabalha sobre o que a anterior lhe deu, então ela fica bloqueada até lá, e a linha dela diz o que espera:

- Num projeto de anúncio, **Roteiro** se abre quando o [briefing está confirmado](brief.md#confirm), porque o roteiro só pode dizer o que está no briefing.
- **Narração** se abre quando há um roteiro, porque o narrador o lê.
- **Cenas** se abre quando há uma narração, porque as cenas são cronometradas pelas palavras dela.
- **Clipes** se abre quando uma cena tem imagem, porque o clipe a anima.
- **Edição** se abre quando as cenas estão planejadas: o editor monta um primeiro corte a partir delas e da narração.
- **Render** e **Publicação** se abrem depois da edição e do render.

Nada é jogado fora quando uma etapa anterior muda. O que foi feito a partir dela aparece como **Desatualizada**, para você saber o que refazer: uma narração depois que o roteiro mudou, as cenas depois que a narração foi refeita. O roteiro de um anúncio escrito antes de o briefing mudar mostra **O briefing mudou** até você [manter ou escrever de novo](brief.md#changes).

<a id="unsaved"></a>
## Texto que você não salvou

O texto que você digitou numa etapa e não salvou fica com o vídeo dele: o [roteiro](script.md#unsaved), as palavras de um [briefing](brief.md#words), o que você digitou no [Dossiê](dossier.md#unsaved), o que é particular de quem [aparece](scenes.md#who-appears) no vídeo, os [prompts](scenes.md#scene) e o [movimento](clips.md#motion) de uma cena, o [formulário](scenes.md#composed) de uma cena composta, o que uma [cena livre](scenes.md#custom) deve mostrar e uma mudança que você pede nela, o formulário de uma [cena 3D](scenes.md#3d), os mesmos dois textos em uma [cena 3D escrita](scenes.md#3d-written), o [prompt de uma tomada](capture.md#take-prompt), as linhas do [cartão final](scenes.md#end-card) de um anúncio e, na Publicação, o [post](uploading.md#metadata) de cada rede, o texto e o prompt da [miniatura](uploading.md#thumbnail), o nome de um [capítulo](uploading.md#chapters) e os [textos para o gerenciador de anúncios](exporting.md#ads). Abra outro vídeo ou outro projeto, ou feche o Bardo: ele está no campo quando você volta, marcado como **Não salvo**, e a etapa diz **não salvo** na faixa. **Salvar** guarda o texto, e o botão ao lado (**Descartar alterações**, **Reverter** ou **Cancelar**) volta ao que estava salvo.

O que é enviado e nunca salvo também fica guardado, sem marca: um pedido no [chat](scenes.md#chat) de uma cena, e o que você pede para uma execução da [pesquisa](dossier.md#research) ou da [bíblia da história](dossier.md#story-bible).

Enquanto você não salva, todo o resto segue o texto salvo: o que é desenhado, animado, checado, renderizado, exportado e postado. Um projeto que você [exporta](your-projects.md) leva só os textos salvos.

Às vezes o texto não está à vista ou não tem mais para onde ir, e um [aviso](#attention) diz isso:

- **Não salvo: …** quando ele está onde você não está olhando, como outra cena, outra rede ou uma aba do Dossiê. **Mostrar** leva até ele.
- **Mudou durante a sua edição: …** quando o texto salvo foi escrito de novo nesse meio-tempo. O campo mantém as suas edições e o aviso mostra o novo texto. Salve para colocar o seu no lugar dele, ou descarte o seu para usar o novo.
- **Texto não salvo que sobrou: …** quando aquilo para que você o digitou não existe mais, por exemplo uma cena que você editou antes de planejar de novo, ou uma entrada do dossiê que foi excluída. Ele nunca vai para outra cena, tomada, capítulo ou entrada: use **Copiar** ou **Descartar alterações**.

<a id="attention"></a>
## O que pede a sua atenção

Embaixo das etapas, uma linha diz o que este vídeo quer que você saiba, na cor do mais grave: quantos avisos há, os dois primeiros em poucas palavras e, quando o Bardo [adiantou](run-ahead.md#unseen) o vídeo, quanto você ainda não viu. Com um aviso só, a linha é o próprio aviso; sem nenhum, não há linha.

**Ver todos** abre os textos completos, do mais grave para o menos, cada um com os seus botões; **Recolher** fecha de novo. O que espera uma resposta sua, o erro do que você acabou de fazer e o motivo de um botão estar desligado não entram na linha: ficam onde você está trabalhando.

<a id="cost"></a>
## Quanto já custou

Os últimos fatos do cabeçalho são o nicho do vídeo, quando ele começou e, assim que algo for pago, quanto o projeto já custou: cada chamada a um provedor para este vídeo, do roteiro aos clipes. Cada geração mostra a estimativa antes de você começar, e uma chamada que passaria de um orçamento ou do [teto](#mode) do vídeo pergunta antes. [Custos](bardo:go/costs) separa os gastos por provedor, canal e vídeo; veja [Suas chaves de API](api-keys.md#budgets) para os orçamentos.

<a id="loose-videos"></a>
## Vídeos avulsos

Um vídeo avulso não tem projeto nem canal: um teste rápido de uma ideia antes de ela ganhar lugar num projeto. Escolha **Sem projeto** no fim do [seletor de projetos](your-projects.md#no-project) e Vídeos lista os vídeos avulsos, com o menu **⋯** (**Mostrar arquivados**, **Arquivar…**, **Excluir…**) como em qualquer vídeo.

**Novo vídeo avulso** ([mostrar](bardo:show/videos#loose-new)), sobre a lista de vídeos avulsos, pede a ideia, um título e um ângulo opcional, e **Configurações de**: um canal cujas configurações o vídeo copia (idioma, país, narrador, formato, estilo, modelos e o resto que um canal dá aos vídeos), ou **Os padrões de um canal novo**. O vídeo guarda essas configurações como suas; mudar o canal depois não muda o vídeo. Só itens globais aparecem nele: um narrador que pertence a um projeto fica de fora, e [Quem aparece](world.md) oferece só a biblioteca global.

Um vídeo avulso passa por todas as etapas, do roteiro à renderização, e exporta uma pasta por rede em Publicação. Sem conta por trás, cada rede aparece como **Arquivo**, com a predefinição dessa rede; ele nunca é enviado nem agendado, e a publicação dele não pode ser vinculada. A pasta dele fica em **Global\Loose videos** na pasta base ([A pasta de um projeto](storage.md#project-folder)).

<a id="loose-ads"></a>
## Anúncios avulsos

**Novo anúncio…** ([mostrar](bardo:show/videos#loose-new-ad)), ao lado de **Novo vídeo avulso** sobre a lista de vídeos avulsos (numa janela estreita, a primeira linha do menu **⋯**), lista os produtos globais prontos para um anúncio: não arquivados, com uma afirmação confirmada na ficha. Cada um é uma linha com o tipo e, no fim, quantos públicos ele tem, ou **Nenhum público ainda**. Sem nenhum pronto, o cartão diz por quê, e **Abrir Produtos** leva aos Produtos da Biblioteca global. Escolher um abre a aba **Ângulos de anúncio** dele na Biblioteca global, no primeiro [público avulso](products.md#loose-audiences), ou em **Novo público…** quando ele não tem nenhum. Aprovar um ângulo ali começa um anúncio avulso na etapa [Briefing](brief.md); a lista marca ele como **Anúncio**.

Um anúncio avulso passa por todas as etapas de um anúncio feito num canal: o roteiro do anúncio e a verificação das afirmações, o plano de cenas com fotos do produto e o produto em uso, a verificação do produto, o cartão final e a renderização. Em Publicar ele exporta uma pasta para cada rede, cada uma com o lembrete de divulgação comercial dessa rede, depois que você reconhece a revisão do anúncio, e as exportações para posicionamentos renderizam todos os formatos. Ele nunca é enviado nem agendado, e não ganha versão em outro idioma.

<a id="move-to-a-project"></a>
## Mover para um projeto

**Mover para um projeto…**, no menu **⋯** de um vídeo avulso, escolhe um canal entre os canais dos projetos ativos, listados como **Projeto › Canal**. Quando o idioma ou o país do vídeo são diferentes dos do canal, o Bardo avisa antes de mover: o vídeo mantém os seus. **Mover o vídeo** dá o canal a ele. Ele passa a usar as contas de rede do canal, então pode ser enviado e agendado como qualquer vídeo, mantém como suas as configurações que tinha, e a pasta dele vai para a pasta do projeto numa tarefa ([Tarefas](jobs.md)). Um vídeo avulso não é movido enquanto uma tarefa dele está na fila ou rodando, nem para um projeto arquivado. Um anúncio avulso continua anúncio, e o formulário avisa: mantém o produto, o briefing com as afirmações e o ângulo, e o briefing não é reaberto. O ângulo fica com o público na aba **Ângulos de anúncio** do produto, marcado **Movido para Projeto › Canal**, e não entra nos ângulos do próprio canal.
