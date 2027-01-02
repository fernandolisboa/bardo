---
id: ai-providers
title: Escolher quem faz o trabalho de IA
group: getting-started
place: settings/work
tour: work-settings
---

# Escolher quem faz o trabalho de IA

A não ser que um canal ou um vídeo escolha outro, o Bardo escreve todo o texto com um provedor só: ideias de vídeo, roteiros, planos de cenas, prompts, títulos e descrições, o chat da cena e as respostas do Pergunte ao Bardo. O **Claude** é o padrão. Se você já paga a **OpenAI** ou o **Google**, qualquer um dos dois pode escrever no lugar, com a sua própria chave. A pesquisa na web, para [dossiês](dossier.md) e [fichas de produto](products.md), é uma escolha à parte, e o modelo que desenha todas as imagens e quem escreve o que uma captura diz também.

Essas escolhas ficam em [Configurações › Quem faz o trabalho](bardo:go/settings/work). Enquanto você não muda, nada muda. [Mostre para mim](bardo:tour/work-settings).

<a id="text"></a>
## Texto

**Texto** ([mostrar](bardo:show/settings/work#text-provider)) escolhe quem escreve toda tarefa de texto:

- **Claude**, o padrão, pela [rota do Claude](claude-plan.md#route): a sua chave do Claude ou o seu plano Claude. O modelo dele, o Claude Opus 5.6, só atende contas que deixam a Anthropic guardar os pedidos por 30 dias, então a chave de uma organização com retenção zero de dados é recusada.
- **OpenAI**, os modelos GPT, pela [rota da OpenAI](chatgpt-plan.md#route): pagos em dólares pela sua [chave da OpenAI](get-api-keys.md#openai) ou pelo seu plano do ChatGPT.
- **Gemini**, os modelos Gemini do Google, pela [rota do Google](google-plan.md#route): pagos em dólares pela sua [chave do Gemini](get-api-keys.md#gemini), a mesma que desenha as imagens das cenas, ou pelo seu plano Google AI.

Um provedor cuja chave ainda não foi salva não pode ser escolhido; o campo diz qual chave salvar. Uma nova escolha vale a partir do próximo pedido. Uma tarefa que está rodando quando você troca falha no pedido seguinte sem enviar nada, então o que uma tarefa escreve nunca fica dividido entre dois provedores; tente de novo para rodá-la com a nova escolha. Conferir o que foi escrito pode ir para um provedor próprio: veja [Revisão por IA](#checks).

Os modelos de texto do Bardo foram afinados no Claude. Outro provedor escreve a partir dos mesmos modelos, então leia o que ele escreve antes de seguir em cima disso.

Os textos na tela dizem quem escreve agora, inclusive quando o vídeo tem a própria escolha; este guia diz *o modelo de texto*.

Um [canal](channels.md#defaults) pode escolher o seu próprio modelo de texto, e um [vídeo](projects.md#models) também, inclusive o do Claude. Uma tarefa desse vídeo é então escrita, calculada e registrada com ele. Ideias de vídeo, ângulos de anúncio, pesquisa e o Pergunte ao Bardo ficam com a escolha feita aqui.

<a id="model"></a>
## Modelo principal

Com a OpenAI ou o Gemini, **Modelo principal** escolhe o modelo com que toda tarefa de texto é escrita:

| Provedor | Modelo principal (o padrão primeiro) | Modelo rápido |
| --- | --- | --- |
| OpenAI | GPT-6.2 Sol, GPT-6.3 Astra | GPT-6 Luna |
| Gemini | Gemini 4 Neon, Gemini 4 Carbon, Gemini Helium | Gemini 3.5 Flash-Lite |

O modelo rápido responde às perguntas curtas do Pergunte ao Bardo quando você escolheu o rápido lá. O modelo mais forte custa mais, e o Gemini Helium custa metade do Gemini 4 Neon, para vídeos mais simples: a estimativa antes de cada tarefa mostra o preço, e [Custos](costs.md) registra cada resposta no provedor e no modelo que a escreveu.

<a id="checks"></a>
## Revisão por IA

**Revisão por IA** ([mostrar](bardo:show/settings/work#ai-checks)) escolhe qual modelo confere o que foi escrito. Ela vale para estas conferências:

- a [checagem do dossiê](script.md#dossier-check) de um roteiro;
- a [checagem de afirmações](script.md#claims) do roteiro de um anúncio e dos [textos de post](uploading.md#ad-review) dele;
- a [revisão de mídia](dossier.md#media-review) das imagens e filmagens encontradas;
- a [revisão do roteiro](ai-reviews.md), que lê como um roteiro se sustenta, quando você pede ou onde você liga;
- a [revisão do plano de cenas](ai-reviews.md#scene-plan), que lê os prompts de imagem antes de serem desenhados, do mesmo jeito;
- a [revisão das imagens](ai-reviews.md#pictures), que olha as imagens desenhadas das cenas, quando você pede ou onde você liga;
- a [revisão dos clipes](ai-reviews.md#clips), que olha cinco quadros de cada clipe, do mesmo jeito;
- a [revisão das entradas de um dossiê](ai-reviews.md#dossier) com as notas da pesquisa, do mesmo jeito;
- a [revisão dos textos do post](ai-reviews.md#post-texts), que lê títulos, descrições, tags, miniatura e capítulos, do mesmo jeito;
- a conferência de um [guia de movimento](clips.md#motion-guide) na folha de contato;
- a conferência dos quadros de uma [cena livre](scenes.md#custom) e de uma [cena 3D escrita](scenes.md#3d-written).

Nenhum modelo de texto lê a narração: a [revisão da narração](ai-reviews.md#narration) é feita por quem faz a sua **Transcrição**.

**O mesmo que escreve**, o padrão, faz o modelo de texto conferir o próprio trabalho. Qualquer outro modelo da lista pode conferir no lugar dele, e um modelo de outra empresa pode achar o que quem escreveu deixou passar; isso nunca é obrigatório. O menu mostra quanto custa conferir um roteiro com cada um. Um modelo cujo provedor está sem chave salva aparece na lista e não pode ser escolhido: ele diz qual chave salvar.

Um [canal](channels.md#defaults) pode escolher o seu, e um [vídeo](projects.md#models) também. Cada um começa em **(padrão)**, que segue o nível de cima; **O mesmo que escreve** é uma resposta própria ali, então um vídeo pode ser conferido por quem o escreve mesmo quando o canal escolheu outro modelo.

O que muda quando outro modelo confere:

- **Dois provedores em uma tarefa.** O roteiro e a conferência viram dois pedidos a dois provedores, cada um pago com a sua chave ou o seu plano e contado no seu orçamento. A estimativa é a soma, e [Custos](costs.md) tem uma linha para cada. Cada provedor mantém a sua rota: passar o texto do Claude de uma tarefa para o seu plano deixa o da OpenAI onde estava.
- **As duas chaves são pedidas antes.** Se falta a chave de quem confere, nada é enviado: salve a chave, ou deixe **Revisão por IA** em **O mesmo que escreve**. Nenhum outro modelo confere no lugar dele.
- **Uma conferência que falha mantém o roteiro.** Rodar a tarefa de novo em [Tarefas](jobs.md) paga só a conferência.
- **Um guia de movimento achado errado volta para quem o escreveu.** O modelo que confere diz o que está errado e não escreve guia nenhum; o que escreveu corrige uma vez. O botão diz quanto um guia costuma custar, e ao lado fica o máximo que pode custar. O [plano Google AI](google-plan.md) não recebe imagens, então um guia que precise dele para a conferência ou a correção passa para a chave do Gemini quando você permite, ou para antes de escrever qualquer coisa.
- **Cada conferência diz quem a fez**, ao lado da data. Mudar esta escolha não deixa nenhuma desatualizada; conferir de novo usa o modelo novo.

A revisão aponta e nunca reescreve: você decide o que fica. Qual modelo lê as miniaturas, o rápido ou o principal do provedor que confere, está em [Configurações › Dossiê](dossier-settings.md#media-review); qual olha as imagens e os clipes das cenas é **Quem revisa imagens e clipes** ([mostrar](bardo:show/settings/work#picture-check-model)), embaixo de **Revisão por IA**.

<a id="scene-writing"></a>
## Escrita de cenas

**Escrita de cenas** ([mostrar](bardo:show/settings/work#scene-writing)) escolhe quem escreve e corrige as [cenas livres](scenes.md#custom) e as [cenas 3D escritas](scenes.md#3d-written). **O mesmo do texto**, o padrão, é o modelo de texto em vigor para o vídeo. Quantas cenas saem certas depende do modelo que as escreve, então esse trabalho pode ter um mais forte só para ele; o menu mostra cerca de quanto uma cena custa com cada um. Os modelos rápidos não são oferecidos: eles não fazem esse trabalho.

Quem confere os quadros é a [Revisão por IA](#checks): **O mesmo que escreve** ali quer dizer este modelo. O [plano Google AI](google-plan.md) não recebe imagens, então uma escrita que precisa dele passa para a chave do Gemini quando você deixa, ou para antes de qualquer coisa ser escrita.

<a id="research"></a>
## Pesquisa na web

**Pesquisa na web** ([mostrar](bardo:show/settings/work#research-provider)) escolhe quem busca na web e lê páginas nas passadas de um dossiê e na pesquisa de um produto:

- **Claude**, o padrão, com a sua chave do Claude. Com o plano Claude também a pesquisa continua na chave.
- **OpenAI**, com a sua chave da OpenAI e a busca na web da OpenAI, no modelo principal escolhido aqui quando a OpenAI também escreve (senão GPT-6.2 Sol). Cada busca ou página que a OpenAI abre custa US$ 0,01 além dos tokens; a estimativa mostra o máximo que uma pesquisa pode custar.
- **Gemini** aparece na lista, mas não pode ser escolhido: o Google não aceita limite de quantas buscas uma pesquisa faz nem de quanto de cada página ela lê, então uma pesquisa ali não teria teto de custo.

Escolher quem escreve nunca muda quem pesquisa, e vice-versa. Uma passada do dossiê pesquisa com o provedor de pesquisa e depois o provedor de texto escreve o que ela achou, então as duas chaves precisam estar salvas.

<a id="decision-engine"></a>
## Motor de decisão

**Motor de decisão** ([mostrar](bardo:show/settings/work#decision-engine)) escolhe o motor que ranqueia as ideias de vídeo em [Ideias](themes-ranking.md), pontua as [sugestões de corte](editor.md) no editor e escolhe o [título](uploading.md#titles) de um vídeo entre três. O motor chama com a chave do provedor dele, de [Chaves e planos](api-keys.md); a estimativa conta no orçamento desse provedor, e os custos ficam registrados nele.

Por enquanto há um motor, o **JEV (TypeSafe)**, que usa a sua chave da TypeSafe. Uma nova escolha vale para o próximo ranqueamento, pontuação ou escolha; uma tarefa já na fila termina com o motor com que começou. A escolha vai num [arquivo de configurações](backup.md#settings-file) junto com as suas outras preferências.

<a id="pictures"></a>
## Modelo de imagem

**Modelo de imagem** ([mostrar](bardo:show/settings/work#picture-model)) escolhe o modelo que desenha todas as imagens: imagens das cenas e retratos do elenco, imagens do mundo, fundos de miniatura, fundos e conceitos de produto e os visuais dos narradores. A [folha de poses](world.md#poses-model) de um personagem tem um modelo próprio, escolhido na folha.

- O **Nano Banana 3**, do Google, é o padrão, pago pela sua [chave do Gemini](get-api-keys.md#gemini).
- O **Nano Banana Pro**, também do Google, é o que mais pensa antes de desenhar e o mais caro; ele é pago pela mesma chave. O Google marcou o Nano Banana 2 como obsoleto e indica o Nano Banana 3 no lugar, então quem o tinha escolhido desenha com o Nano Banana 3.
- Os modelos **GPT Image** da OpenAI, em qualidade padrão ou fina, são pagos pela sua [chave da OpenAI](get-api-keys.md#openai).

O menu mostra quanto custa uma imagem de cena com cada modelo. Um modelo cujo provedor não tem chave salva aparece na lista e não pode ser escolhido: ele diz qual chave salvar. Um [canal](channels.md#defaults) pode escolher o seu próprio modelo, com que os vídeos dele desenham no lugar deste.

Um trabalho de imagem nunca troca de modelo sozinho. Ele desenha com o modelo em vigor quando começa, pago com a chave desse modelo; sem a chave, ele para e diz qual salvar. Um modelo que o provedor descontinua desenha como o que o provedor indica no lugar; uma escolha que nenhum provedor oferece mais para o trabalho com esse motivo até você escolher outra. [Custos](costs.md) e os detalhes de cada imagem dizem o modelo que a desenhou, e a estimativa antes de cada trabalho já conta o modelo que ele vai usar.

<a id="per-video"></a>
## Modelos de IA de cada vídeo

O modelo de texto, o da revisão por IA, o de imagem e o de vídeo escolhidos aqui e em um [canal](channels.md#defaults) são de onde cada vídeo parte. **Modelos de IA de cada vídeo** ([mostrar](bardo:show/settings/work#models-per-video)) diz se um vídeo pode ter os seus:

- **Cada vídeo pode escolher**, o padrão: as configurações de um vídeo têm um grupo [Modelos](projects.md#models). Um vídeo que não escolhe nada segue o canal.
- **Sempre os do canal**: nenhum vídeo pergunta, e todos são feitos com os modelos do canal. O que os vídeos tinham escolhido fica guardado e volta a valer quando você muda isto de volta.

Uma cena que escolheu o seu modelo de vídeo fica com ele nos dois casos.

<a id="transcription"></a>
## Transcrição

**Transcrição** ([mostrar](bardo:show/settings/work#transcription-provider)) escolhe quem escreve o que uma [captura](capture.md) diz, palavra por palavra com o tempo de cada uma, para conferir se ela segue o roteiro antes de a voz ser paga. Também escolhe quem ouve uma narração para a [revisão da narração](ai-reviews.md#narration), e quem [lê um vídeo de origem](highlights.md#reading):

- **ElevenLabs**, o padrão, com a sua chave da ElevenLabs. Em um vídeo de origem, também diz quem fala, e risadas, aplausos e outros sons.
- **Google**, com o Gemini Transcribe na sua chave do Gemini (cerca de US$ 0,19 por hora de som). Dá para escolher depois que a chave do Gemini é salva. Em um vídeo de origem, também diz quem fala, e não diz os sons.

A voz de uma captura, a limpeza dela e o tempo das palavras ficam com a ElevenLabs, seja qual for a escolha. Uma captura que já está sendo importada fica com o provedor com que começou, e a estimativa antes de importar calcula com o que está valendo. O mesmo vale para um vídeo de origem sendo lido, e o que já foi lido continua quando você muda a escolha.

<a id="narration-model"></a>
## Narração da ElevenLabs

**Narração da ElevenLabs** ([mostrar](bardo:show/settings/work#narration-model)) escolhe o modelo com que as suas vozes da ElevenLabs leem, tanto numa narração quanto na amostra de um narrador:

- **Multilingual v2**, o padrão: estável em roteiros longos, e segue os quatro [presets](personas.md#presets).
- **Eleven v4**: mais expressivo, pelo mesmo preço, US$ 0,08 por 1.000 caracteres. Segue só **Estabilidade** e **Similaridade**.

Toque a [amostra](personas.md#sample) de um narrador com cada um antes de mudar o som de um canal. Uma narração que já está na fila fica com o modelo com que entrou, e as narrações que você já tem ficam como estão.

- **Vozes clonadas.** Um clone instantâneo lê com os dois modelos. Um clone profissional precisa antes ser treinado para o Eleven v4: no site da ElevenLabs, abra **My Voices** e use o botão de mais ao lado do Eleven v4. Até lá o modelo o recusa, e a narração falha dizendo isso: escolha outra voz para o narrador, ou o Multilingual v2, e gere de novo.
- **Palavras entre colchetes.** O Eleven v4 as entende como instruções para interpretar, como uma risada ou um sussurro. Para nenhuma ser interpretada de surpresa, o Bardo as envia entre parênteses: elas são lidas como o resto do roteiro, e as legendas mostram o roteiro como você escreveu.

<a id="video-analysis"></a>
## Análise de vídeo

**Análise de vídeo** ([mostrar](bardo:show/settings/work#video-analysis-provider)) escolhe quem analisa os arquivos de vídeo de onde um [estilo aprendido](styles.md) é aprendido:

- **Google**, o padrão: o Gemini na sua chave do Gemini recebe a cópia pequena do trecho, que o Bardo remove do Google assim que a análise volta.
- **OpenAI**, depois que a chave da OpenAI é salva: o GPT-6.3 Astra nunca recebe o arquivo. A cópia fica neste computador, e o modelo pede ao Bardo o que quer ver (quadros numa taxa e num tamanho, uma parte recortada da imagem ou o som de um trecho), em poucos turnos, dentro de um orçamento que o Bardo controla, e então responde. Uma parada no meio termina com uma resposta a partir do que já foi lido. A estimativa antes de aprender é o máximo que esses turnos podem custar, cerca de US$ 5 por um trecho de 10 minutos, contra cerca de US$ 0,15 com o Google; Custos registra cada turno quando ele é respondido.

Links do YouTube são sempre analisados pelo Google, pelo endereço: a OpenAI não lê endereços. Um aprendizado que já está na fila fica com o provedor com que começou.

<a id="analysis-limit"></a>
## Limite de análise

**Limite de análise** ([mostrar](bardo:show/settings/work#analysis-limit)) é o máximo de minutos de um [vídeo de referência](styles.md#reference-videos) que o Bardo analisa ao aprender um estilo: 10 por padrão, de 1 a 60. Digite um número e aperte Enter; um número fora da faixa vai para o mais próximo possível. Um vídeo mais longo é cortado ali antes de qualquer envio, e uma análise custa mais quanto mais longo o trecho. Vídeos de referência já adicionados mantêm os trechos que têm. O limite também aparece onde um vídeo de referência é adicionado, e vai num [arquivo de configurações](backup.md#settings-file).

<a id="narration-voices"></a>
## Vozes de narração

Não há ajuste de quem narra: a voz do narrador decide. Uma voz da sua conta na ElevenLabs é lida pela ElevenLabs, com o modelo escolhido em [Narração da ElevenLabs](#narration-model); uma das vozes prontas do Gemini, do Google, é lida pelo Gemini 3.8 Flash TTS na sua chave do Gemini, cerca de US$ 18 por milhão de tokens de saída (25 tokens por segundo de fala), e depois ouvida pelo Gemini Transcribe para dar o tempo de cada palavra às legendas. Escolha a voz em [Narradores](personas.md#voice). Vozes clonadas, troca de voz, limpeza de uma gravação e o tempo de uma gravação importada ficam com a ElevenLabs.

<a id="routes"></a>
## Chave ou plano

**Chave ou plano** diz o que paga o texto de um provedor de que você tem os dois: a sua chave de API ou o plano que você assina. A **Rota do Claude** ([mostre para mim](bardo:show/settings/work#claude-route)) está explicada em [A rota do Claude](claude-plan.md#route), a **Rota da OpenAI** ([mostre para mim](bardo:show/settings/work#openai-route)) em [Usar o seu plano do ChatGPT](chatgpt-plan.md#route) e a **Rota do Google** ([mostre para mim](bardo:show/settings/work#google-route)) em [Usar o seu plano Google AI](google-plan.md#route). O plano em si é preparado e verificado em [Configurações › Chaves e planos](bardo:go/settings/keys). Embaixo de cada rota, **Quando uma rota não puder pagar** diz se a outra atende um pedido que a primeira recusou.

<a id="failures"></a>
## Quando um provedor falha

Um provedor que falha, fica sem crédito ou não tem chave para a tarefa com o motivo, que [Tarefas](jobs.md) mostra começando pelo nome do provedor. O Bardo nunca manda o pedido para outro provedor por conta própria: os modelos de texto foram afinados em um modelo, e o mesmo pedido seria pago duas vezes. Resolva o que o motivo diz, ou escolha outro provedor aqui, e rode a tarefa de novo.

<a id="privacy"></a>
## O que é enviado

O que uma tarefa de texto envia (o texto do pedido e, nas tarefas que olham imagens, as imagens) vai para o provedor que você escolheu, sob os termos dele. Veja [Privacidade](privacy.md).
