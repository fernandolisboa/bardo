---
id: channels
title: Canais
group: publishing
place: channels
tour: channels
---

# Canais

Um canal é um nicho para um mercado: um assunto, um idioma, um país e um narrador. Todo o resto depende de um canal: as pesquisas, as ideias de vídeo, os projetos e as [contas de rede](network-accounts.md). Os canais ficam em [Canais](bardo:go/channels). [Mostre a tela para mim](bardo:tour/channels).

<a id="list"></a>
## Seus canais

A lista mostra cada canal com o nicho e o país. A tela abre no canal que você usou por último, o do vídeo aberto ou criado mais recentemente, ou no primeiro da lista enquanto não há vídeo. Escolha outro para editá-lo ao lado da lista; **Novo canal** limpa o formulário para um canal novo.

Um canal novo pede primeiro o nome e, depois, o nicho, o idioma, o país e o narrador. Só o nome é obrigatório. Visual e temas, vídeos, produção, edição e gráficos ficam fechados embaixo, cada grupo com os valores iniciais embaixo do nome, em três linhas no máximo: clique no nome de um grupo, ou nos valores embaixo dele, para abri-lo e mudar o que quiser, agora ou depois.

**Criar canal** (ou **Salvar alterações**), no pé do formulário, acende quando há algo para salvar. Enquanto está apagado, a linha ao lado diz por quê (numa janela estreita, a dica do botão): nada mudou, ou o canal ainda não tem nome. Um canal pertence a um [projeto](your-projects.md); **Mover para outro projeto…**, no menu **⋯** ao lado do título do formulário, passa o canal para outro ([O projeto dele](#project)).

<a id="niche"></a>
## Nicho e temas

- **Nicho**: do que o canal trata, em poucas palavras (por exemplo *história espacial*), até 100 caracteres. A [pesquisa](niche-research.md) dá nota a ele, e as [ideias de vídeo](themes-ranking.md) são escritas para ele.
- **Temas**: os assuntos a que o canal sempre volta, um por linha. Ideias e roteiros se apoiam neles, para um canal de história espacial ficar em missões, astronautas e descobertas.

<a id="look"></a>
## Notas de estética

Como os vídeos do canal devem parecer: a paleta, o clima, a época, o que evitar. Ideias e roteiros levam essas notas junto, e os prompts das cenas escritos a partir do roteiro também, para todo vídeo manter a cara do canal. Sem um [estilo visual](#style) escolhido, as notas também dizem como as imagens são desenhadas.

<a id="style"></a>
## Estilo visual

Como as imagens do canal são desenhadas. Escolha um de 26 estilos: Fotorrealista, Cinematográfico, Foto documental, Foto analógica antiga, Film noir, Animação 3D, Desenho animado 2D, Anime, Mangá, História em quadrinhos, Livro ilustrado, Aquarela, Pintura a óleo, Esboço a lápis, Desenho a nanquim, Ilustração flat, Recorte de papel, Massinha (stop motion), Pixel art, Low poly, Isométrico, Cyberpunk neon, Synthwave, Fantasia sombria, Xilogravura colorida e Quadro-negro. O menu filtra enquanto você digita.

O Bardo acrescenta o texto próprio do estilo a cada imagem de cena, a cada retrato do elenco e ao fundo da miniatura, e diz ao modelo de texto qual é o estilo, para os prompts das cenas descreverem o que se vê e deixarem o desenho por conta do estilo. Toda imagem é pedida com o mesmo visual, nas mesmas palavras, sem que nenhum prompt precise repeti-lo. Com um estilo escolhido, deixe nas notas de estética só o que o estilo não decide: o clima, a época, o que evitar.

**Pelas notas do canal** não acrescenta nada: o visual vem das notas de estética, como o modelo de texto as lê e repete em cada prompt, do jeito que todo canal funcionava antes dos estilos. Canais criados antes dos estilos ficam assim até você escolher um.

Cada projeto segue o estilo do canal, a não ser que escolha o próprio ([Projetos](projects.md#style)). Trocar o estilo não desenha nada e não muda nada do que já foi desenhado; a etapa [Cenas](scenes.md#style) diz quantas cenas estão em outro estilo e oferece desenhá-las de novo. Isso vale para todo vídeo que segue o canal, inclusive os prontos: um vídeo que você quer manter como está não precisa de nada, e um que ainda está sendo desenhado continua no estilo novo, a não ser que você escolha o anterior no projeto.

<a id="market"></a>
## Idioma e país

- **Idioma do conteúdo**: o idioma em que os roteiros, a narração e os textos dos posts do canal são escritos.
- **País-alvo**: o público que o canal quer alcançar. A [pesquisa](niche-research.md#market) lê tendências e concorrência desse país.

Cada conta de rede do canal ainda pode postar em outro idioma; veja os [padrões de metadados](network-accounts.md#metadata).

<a id="persona"></a>
## Narrador padrão

O [narrador](personas.md) do canal: a voz, o tom e o estilo de roteiro. Um projeto novo começa com ele, e o projeto pode escolher outro narrador. O mesmo pode narrar vários canais; **Sem narrador padrão** deixa a escolha para cada projeto.

<a id="format"></a>
## Formato do vídeo

- **Short (9:16, menos de um minuto)**: um vídeo vertical de 45 a 60 segundos, que todas as redes aceitam. Canais novos começam assim.
- **Longo (16:9, 8 a 10 min)**: um vídeo deitado de 8 a 10 minutos, para o YouTube. As outras redes mantêm os presets delas (verticais, menos o 16:9 do Kick), e um corte mais longo do que uma delas aceita fica [bloqueado](render.md#gates) só para ela, então um vídeo longo é, na prática, um vídeo de YouTube.

O formato define o tamanho do roteiro que o modelo de texto escreve, o formato em que as imagens e os clipes das cenas são feitos, o formato de um corte novo no editor e qual [preset de render](render.md#targets) o YouTube usa. Ele também define a duração dos vídeos que a [Pesquisa](niche-research.md#format) mede. Cada projeto segue o formato do canal, a não ser que escolha o outro ([Projetos](projects.md#format)). A mudança vale para o que for feito depois; roteiros, imagens e cortes já feitos mantêm o formato.

<a id="production"></a>
## Modo de produção

Como os vídeos do canal são feitos: quais cenas viram clipes de IA e com qual modelo, de só imagens com movimento (**Econômico**) a todas as cenas animadas em 1080p (**Tudo animado, premium**). Canais novos começam no **Gancho animado**, com os primeiros 10 segundos animados pelo Kling 3.0 em 1080p; canais criados antes dos modos ficam em **Tudo animado, modelo do canal**, então nada muda para eles até você escolher outro. Cada projeto segue o modo do canal, a não ser que escolha o seu, e mostra quanto o vídeo inteiro custa em cada modo antes de gerar qualquer coisa ([Projetos](projects.md#mode)).

<a id="defaults"></a>
## Modelo de vídeo, legendas, transições e movimento

- **Modelo de texto**: o modelo que escreve os vídeos do canal: roteiros, planos de cenas, prompts, títulos e descrições. Manter o padrão segue [quem escreve nas Configurações](ai-providers.md#text); só dá para escolher um modelo com a chave salva ou com o plano conectado, e o menu mostra quanto custa um roteiro com cada um. Ideias, pesquisa e ângulos de anúncio ficam com o das Configurações.
- **Revisão por IA**: o modelo que confere os roteiros, os anúncios e a mídia encontrada do canal ([Revisão por IA](ai-providers.md#checks)). Manter o padrão segue as Configurações; **O mesmo que escreve** faz o modelo de texto acima conferir o próprio trabalho, digam o que disserem as Configurações. O menu mostra quanto custa conferir um roteiro com cada um.
- **Revisões que começam sozinhas**: quais [revisões por IA do seu trabalho](ai-reviews.md#by-itself) começam quando termina o trabalho que elas leem, em todo vídeo do canal. Todas desligadas até você marcar.
- **Modelo de vídeo**: o modelo que anima as imagens das cenas do canal em clipes curtos, pelo Higgsfield, pelo Kling ou pelo Google, no [modo de produção](#production) **Tudo animado, modelo do canal**; os outros modos escolhem o seu modelo. Manter o padrão segue o primeiro provedor, na ordem Higgsfield, Kling, Google, com chave salva, e o modelo padrão desse provedor quando ele muda: só com uma chave do Kling ou do Gemini, os clipes vão para o Kling ou para o Gemini Omni Flash, nunca para um provedor sem chave. Um canal salvo com um modelo que o provedor descontinuou depois mostra o modelo que ficou no lugar. Qualquer cena pode escolher outro modelo na etapa [Clipes](clips.md#model).
- **Modelo de imagem**: o modelo que desenha as imagens do canal: imagens das cenas, retratos do elenco, imagens do mundo no visual dele, fundos de produto e o fundo da miniatura. Manter o padrão segue o [modelo de imagem das Configurações](ai-providers.md#pictures); só dá para escolher um modelo cujo provedor tem chave salva.
- Um vídeo pode escolher um modelo de texto, de imagem ou de vídeo só seu nas [configurações dele](projects.md#models); enquanto não escolhe, segue estes.
- **Clipes das cenas**: **Clipes finais direto** (o padrão) faz o clipe de cada cena na resolução do modelo; **Primeiro um rascunho em 480p** faz um rascunho barato que você aprova antes de pagar pelo final ([Rascunho primeiro](#clip-drafts)).
- **Duração dos clipes** e **Esticar um clipe em até**: se um clipe um pouco mais curto que a cena é comprado e reproduzido em câmera lenta, e até quanto ([Duração dos clipes](#clip-length)).
- **Profundidade da pesquisa do dossiê**: até onde os [dossiês](dossier.md#research) dos vídeos do canal são pesquisados: **Como em Configurações** segue [Configurações › Dossiê](dossier-settings.md#research-depth); **Rápida**, **Completa** ou **Exaustiva** trocam isso. Uma execução ainda pode escolher outra profundidade.
- **Modelo de tomada**: o modelo que faz o narrador interpretar cada tomada de uma captura, pelo Higgsfield, pelo BytePlus ModelArk ou pelo Kling: o Kling 3.0 Motion Control no Higgsfield, a não ser que você escolha outro. Qualquer tomada pode escolher outro ([Clipe interpretado](capture.md#performed)).
- **Estilo de legenda**: o visual das legendas nos projetos novos do canal. Cada projeto pode escolher outro estilo no [editor](editor.md#captions).
- **Palavra falada**: a cor em que acende a palavra sendo dita, nos projetos novos do canal. **Amarelo** é o padrão de um canal novo; **Desligado** é onde começam os canais criados antes disso existir, para que seus cortes e renders fiquem como estavam. Cada projeto pode escolher outra cor no [editor](editor.md#captions).
- **Transição padrão** e a **Duração** dela: o que o editor põe num corte quando você aperta **T** ou escolhe uma transição para um clipe; uma fusão de 0,5 s, a menos que você mude. Cada corte pode usar outra ([Transições](editor.md#transitions)).
- **Movimento nas imagens** e a **Intensidade** dele: como a câmera passeia por cada imagem parada num corte novo, o efeito Ken Burns. **Variado** (o padrão de um canal novo, com intensidade **Média**) dá a cada cena um zoom ou pan diferente do anterior; **Nenhum** deixa as imagens paradas, e é onde começam os canais criados antes de existir movimento, para os cortes e renders deles ficarem como estavam; ou escolha um movimento para todas as cenas. Cortes já feitos guardam os movimentos que têm, e cada imagem pode usar outro ([Movimento nas imagens](editor.md#motion)).
- **Profundidade**: se um corte novo move as imagens [com profundidade](editor.md#motion-depth), o que está perto se movendo um pouco mais do que o que está longe. Ligada num canal novo, e só nas imagens cujo estilo aguenta; desligada nos canais criados antes de ela existir, para os cortes e renders deles ficarem como estavam. Renderizar uma imagem com profundidade leva cerca de 2 a 3 vezes mais.
- **Estilo da miniatura**: como fica o texto das miniaturas novas do canal no YouTube, Forte a menos que você mude. Cada vídeo pode escolher outro ([Miniatura](uploading.md#thumbnail)).

<a id="model-picker"></a>
## Escolher um modelo

Os dois modelos são escolhidos um passo de cada vez, cada um num menu curto: **Provedor** (Higgsfield, Plano Higgsfield, Kling, Gemini, BytePlus ModelArk), **Modelo** (Kling, Seedance, Wan, Happy Wan, Hailuo, Gemini Omni…), **Versão** (4.0, 3.0, 2.6, 2.5 Turbo…) e, quando a versão vem em mais de uma, **Variante** (Standard ou Pro, 720p ou 1080p, Motion Control…). Um passo com uma só opção aparece esmaecido. Trocar um passo mantém os passos seguintes quando a nova escolha os oferece: trocar o Kling 3.0 do Higgsfield para o Kling mantém o Kling 3.0. A primeira opção de **Provedor** segue o padrão, e o botão então mostra o provedor do padrão com **(padrão)**. O mesmo seletor escolhe o modelo de uma cena em [Clipes](clips.md#model) e o de uma tomada em [Captura](capture.md#performed).

<a id="clip-length"></a>
## Duração dos clipes

Alguns modelos de vídeo só fazem clipes de poucas durações fixas, como 5 ou 10 segundos no Kling 2.6. Uma cena narrada por 6 segundos levaria o clipe de 10, e 4 dos segundos pagos nunca apareceriam.

- **Duração dos clipes**: **Clipe mais curto, em câmera lenta** (o padrão): quando a cena é um pouco mais longa que uma das durações do modelo, o Bardo pede essa duração e a reproduz mais devagar, para terminar junto com a cena. **Sempre cobrir a cena** pede a primeira duração que cobre a cena e corta o que sobra.
- **Esticar um clipe em até**: quanto um clipe pode durar além da duração com que foi feito, de 5% a 100%, de 5 em 5, e 40% a menos que você mude. Com 40%, um clipe de 5 segundos cobre uma cena de até 7 segundos, e uma cena mais longa leva a duração seguinte. Um limite menor deixa o movimento mais perto do que o modelo fez e paga mais segundos; um maior desacelera mais e paga menos. Só aparece enquanto os clipes ficam em câmera lenta.

Modelos que aceitam qualquer duração dentro de uma faixa não mudam: os clipes deles são feitos com a duração da cena. As duas escolhas valem para os próximos clipes; um clipe já feito continua tocando do jeito em que foi feito ([Clipes em câmera lenta](clips.md#stretch)).

<a id="clip-drafts"></a>
## Rascunho primeiro

**Clipes das cenas** escolhe como os clipes das cenas do canal são pagos. Com **Primeiro um rascunho em 480p**, uma cena cujo modelo de vídeo tem rascunho (Seedance 2.0 e 2.5 no plano da Higgsfield, 2.5 no BytePlus ModelArk) recebe primeiro um rascunho barato em 480p, cerca de um quarto do preço em 1080p, e o final só depois que você aprova o rascunho. O final mantém esse rascunho: o Seedance 2.5 o finaliza, o do Seedance 2.0 passa por upscale; uma nova geração só acontece quando você pede **Em resolução final**. Modelos sem rascunho fazem os clipes como antes, e clipes já feitos ficam como estão ([Rascunhos e finais](clips.md#drafts)).

<a id="default-style"></a>
## Estilo padrão

Um canal em edição mostra **Estilo padrão** abaixo do formulário: o [estilo aprendido](styles.md#in-use) com que os vídeos dele começam. Escolha um dos estilos do projeto ou um global, ou **Sem estilo padrão**; é opcional, e não é o [estilo visual](#style) lá de cima, que diz como as imagens são desenhadas.

**Seções em uso** lista Visual, Roteiro, Ritmo, Música e Narração, cada uma com o texto do estilo e para onde ele vai. Marque as que devem atuar; uma seção sem texto não pode ser marcada, nem o Visual sem linha de renderização. Com o Visual ligado, os vídeos que seguem o padrão são desenhados no [visual aprendido](styles.md#learned-look) do estilo em vez do estilo visual do canal. Um estilo recém-escolhido começa com todas as seções que têm texto ligadas.

Antes de salvar, o Bardo lista os vídeos em andamento do canal que seguem o padrão: eles passam a usar a mudança na próxima etapa. Vídeos publicados e arquivados não entram na lista, e nada do que já foi feito muda. O **Salvar** daqui salva só o estilo padrão, separado do Salvar do formulário.

Com um estilo em uso, os [ajustes sugeridos](styles.md#apply) dele aparecem abaixo das seções, cada um como o canal tem agora e como é sugerido. **Aplicar a este canal** os salva no canal, e o formato, as legendas, a transição, o movimento e o [grafismo](#graphics) do formulário mostram o que foi salvo; os outros campos ficam como você deixou. Nada é aplicado até você clicar.

Cada vídeo ainda pode escolher outro estilo, outras seções ou nenhum ([Estilo deste vídeo](projects.md#learned-style)). Um canal em criação ganha estilo padrão depois de existir.

<a id="finish"></a>
## Acabamento

**Acabamento** é como as imagens dos cortes novos do canal são tratadas, desenhadas ou encontradas: **Nenhum** (o padrão, cada imagem como é), **Neutro**, **Documental**, **Envelhecido**, **Cinematográfico** ou **Vívido** ([Acabamento](editor.md#finish) mostra cada um num cartão de teste). Um corte já feito mantém o seu, e cada vídeo pode escolher outro no editor. Um arquivo de configurações leva o acabamento junto com o canal.

<a id="graphics"></a>
## Grafismo

**Grafismo** ([mostrar](bardo:show/channels#channel-graphics)) é como o Bardo desenha as [cenas compostas](scenes.md#composed) dos vídeos do canal: números, comparações, listas, linhas do tempo e citações. Mudar não custa nada. Uma cena de exemplo, no idioma e no formato do canal, é desenhada de novo no seu computador a cada campo que você muda.

- **Começar de** preenche todos os campos com uma de oito combinações prontas, de **Noite: ciência, história** a **Ardósia: negócios, ensino**. Mude qualquer coisa depois e ele mostra **Sua combinação**. Um canal novo começa com a primeira combinação que nenhum outro canal seu usa.
- **Fundo**, **Texto**, **Destaque** e **Texto secundário** são cores escritas com `#` e seis dígitos, como `#f2b134`. Com **Fundo, embaixo** preenchido, o fundo passa para essa cor em direção à base; vazio, é uma cor só.
- Embaixo de uma cor difícil de ler no fundo, o Bardo avisa: texto com contraste abaixo de 4,5 para 1, destaque ou texto secundário abaixo de 3 para 1. É um aviso: você pode salvar mesmo assim.
- **Fontes** é um par de fontes, uma para títulos e números grandes e outra para o resto: **Cartaz**, **Limpa**, **Editorial** ou **Técnica**. **Cantos** e **Espessura das linhas** dão forma às barras, caixas e linhas.
- **Propor cenas compostas** deixa o planejador de cenas sugerir cenas compostas onde a narração traz um número, uma data, uma lista ou uma citação, ou onde um personagem que aparece pode falar com quem assiste ([como](scenes.md#composed-proposed)). Vem ligado em canais novos e desligado nos que você já tinha, e o plano de cenas custa um pouco mais com ele.
- **Propor cenas livres** deixa que ele peça também [cenas livres](scenes.md#custom), onde a narração explica algo que precisa ser visto em movimento. Vem desligado em todo canal até você ligar, porque escrever uma é pago: a linha abaixo diz o máximo que uma custa com os modelos do canal. O planejamento não escreve nenhuma; cada uma espera por você em Cenas.
- **Propor mapas em relevo** deixa que ele proponha [mapas em relevo](scenes.md#3d-map) onde a narração diz onde algo fica. Vem desligado em todo canal até você ligar, e aparece depois que um Blender [passou no teste](3d-scene-settings.md#test) neste computador. O planejamento não busca nem desenha nada; cada mapa espera por você em Cenas.

Os vídeos do canal seguem o grafismo dele. Antes de você salvar uma mudança, o formulário diz quantas cenas são compostas de novo; ao salvar, o Bardo as compõe em segundo plano, de graça.

<a id="graphics-kept"></a>
## Vídeos publicados mantêm o grafismo

Um vídeo com cenas compostas mantém o grafismo que tinha quando é exportado, enviado ou ligado à publicação dele. Uma mudança posterior no canal não mexe nele, então ele é renderizado de novo como saiu. As [configurações](projects.md#graphics) dele mostram **Grafismo mantido de quando o vídeo saiu**, e **Voltar a seguir o canal** descarta essa cópia, depois de dizer quantas cenas são compostas de novo.

<a id="project"></a>
## O projeto dele

Um canal em edição mostra, embaixo do título do formulário, o [projeto](your-projects.md) a que pertence. **Mover para outro projeto…**, no menu **⋯** ao lado do título, escolhe o projeto para onde ele vai, e o canal leva junto as ideias, os vídeos, as contas nas redes e a mídia; depois disso ele sai das telas deste projeto. O Bardo diz o que impede a mudança enquanto uma publicação espera o horário, uma tarefa do canal está na fila ou em andamento, um vídeo dele tem uma versão localizada em outro canal do projeto, ou o canal ou um vídeo dele usa um estilo aprendido que é deste projeto: veja [Mover um canal](your-projects.md#move).

<a id="accounts"></a>
## Depois: as contas de rede

Um canal posta pelas suas contas, uma por rede. Adicione-as em [Contas](bardo:go/accounts): cada uma tem o @ com que posta, os metadados de que todo post parte e o preset de render dos arquivos. Veja [Contas de rede](network-accounts.md).
