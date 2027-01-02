---
id: scenes
title: Cenas e imagens
group: production
place: videos/scenes
tour: scenes
---

# Cenas e imagens

As cenas dividem a narração nos planos que o vídeo mostra, cada um com uma imagem. Elas ficam na etapa [Cenas](bardo:go/videos/scenes) de um projeto, e a etapa [Clipes](clips.md) as anima. [Mostre a etapa para mim](bardo:tour/scenes).

<a id="who-appears"></a>
## Quem aparece

Antes de planejar, **Quem aparece** escolhe os personagens, lugares e objetos do [mundo](world.md) que este vídeo mostra, entre o Mundo do projeto e a biblioteca global: até três personagens, três lugares e seis objetos, cada um com uma **instrução para este vídeo** (só nas últimas cenas, por exemplo), que [fica com o vídeo](projects.md#unsaved) até você salvar. Escolher um personagem oferece primeiro os [pertences](world.md#belongings) dele. O plano recebe os personagens como **elenco fixo** (com os pertences), os lugares como **lugares fixos** e os objetos como **objetos fixos**: o nome, a aparência como está escrita e as notas, e o modelo de texto pode acrescentar figurantes e lugares do vídeo, mas nunca outro item do mundo. As cenas são desenhadas com as [imagens de referência](world.md#pictures), no visual do vídeo, dos personagens que mostram, do lugar onde acontecem e dos objetos que mostram (até três por cena), cada uma desenhada antes se ainda não existir; um objeto ou lugar cuja imagem não pôde ser desenhada é desenhado a partir da descrição. Sem nada escolhido, o plano é pedido exatamente como antes. Um personagem com uma [folha de poses](world.md#poses) também pode ser [proposto de pé em uma cena composta](#composed-proposed).

Quem o vídeo mostra é um fato ao lado do título: o primeiro nome escolhido e quantos mais. Quando não cabe, ele fica atrás do **+N** dali. Clique em um dos dois, ou abra as [configurações do vídeo](projects.md#settings), para escolher. Se você muda a escolha depois que as cenas foram planejadas, o fato fica com a cor de alerta, e o motivo aparece na [linha de avisos](projects.md#attention) do vídeo, até planejar de novo.

Ele também aparece em [Ideias](themes-ranking.md) logo abaixo de **Vídeo iniciado**, para você escolher ao criar o vídeo. Mudar quem aparece depois que as cenas foram planejadas marca o plano para revisão: a etapa avisa até você planejar de novo.

<a id="plan"></a>
## Planejar e desenhar

**Planejar cenas** faz o modelo de texto transformar a narração num storyboard, a partir do **modelo de prompts de imagem** ([Modelos de prompt](templates.md)), das notas de estética do canal e do [estilo visual](#style) do vídeo. Primeiro ele escreve a história que as imagens contam da primeira à última, depois divide a narração em cenas pelas frases, de modo que cada cena continue a anterior, e escreve um prompt de imagem e um [prompt de movimento](clips.md#motion) para cada uma. Ele também lista as [pessoas que voltam](#cast) e os [lugares aos quais o vídeo volta](#same-place).

O modelo do Bardo pede uma cena nova a cada 4 a 8 segundos, mais ou menos, quando muda o assunto, o lugar ou o momento. Um Short, e qualquer vídeo com [duração](projects.md#length) própria, abre mais rápido: até o segundo 10 a imagem muda a cada 2 a 4 segundos, quase a cada frase, e a primeira cena mostra o que as primeiras palavras dizem. Uma cena sempre começa numa frase, então uma frase longa fica com uma cena só; o [roteiro](script.md#shape) de um Short é pedido com frases curtas ali. Uma abertura assim tem uma ou duas imagens a mais para desenhar.

O plano cresce com a narração: um vídeo de um minuto tem de dez a doze cenas, um de dez minutos cerca de cem, e esse plano leva alguns minutos para o modelo de texto escrever. O Bardo lê a resposta enquanto ela é escrita, então um plano longo não é abandonado enquanto ainda está chegando, e o preço em **Planejar cenas** acompanha a duração da narração. Uma narração que pode render mais de cerca de 245 cenas (pouco mais de 16 minutos de frases curtas, mais quando elas são longas) não é planejada: o plano poderia não caber numa resposta, e uma resposta cortada é paga e perdida. A etapa avisa no lugar do botão; use uma narração mais curta ou divida o vídeo em mais de um.

Cancelar o plano em [Tarefas](jobs.md#cancel) para ele em instantes: o Bardo fecha o pedido em vez de esperar o fim da resposta, e [Custos](costs.md#spent) conta uma estimativa do que o modelo de texto pode ter cobrado. Quando a resposta inteira chega bem na hora em que você cancela, ela está paga e fica guardada: **Planejar cenas** faz o plano a partir dela sem pedir de novo ao modelo de texto. O mesmo vale para uma resposta que chegou e cujo plano o Bardo não conseguiu salvar. Enquanto um plano ou uma tarefa de imagens cancelada termina o que já tinha enviado, a etapa diz **Cancelada. Terminando o que já tinha sido enviado…** e não começa nada novo, para o mesmo trabalho não ser pago duas vezes; no caso de uma imagem sendo desenhada, isso pode levar o tempo dessa imagem.

Antes de você pagar pelas imagens, a [revisão do plano de cenas](ai-reviews.md#scene-plan) pode fazer o modelo da sua revisão por IA ler os prompts de imagem e deixar notas acima deles. Ela não reescreve nenhum.

**Gerar N imagens** então desenha, numa só tarefa e em ordem, cada cena que ainda não tem imagem: cada imagem é desenhada com [imagens anteriores do vídeo](#same-place) ao lado do prompt, para que as cenas pareçam um só vídeo. O modelo de imagem (o Nano Banana, por padrão) desenha cada uma a 2K no formato do [vídeo](projects.md#format), 9:16 para um Short e 16:9 para um vídeo longo, e o provedor dele cobra cada imagem; uma cena que o provedor recusa não para as outras, e tentar a tarefa de novo desenha só as cenas que ela ainda não desenhou: uma cena cuja imagem a tarefa já entregou não é desenhada de novo, mesmo que você tenha rejeitado ou substituído essa imagem depois, nem uma que você desenhou à parte depois que a tarefa começou. O botão diz quanto a rodada custa. Planejar exige uma chave do modelo de texto, e desenhar uma do modelo de imagem ([Suas chaves de API](api-keys.md#providers)).

<a id="list"></a>
## As cenas

As cenas aparecem em ordem, cada uma com o número, a imagem no formato do vídeo, o tempo e como está: **A gerar**, **Revisar**, **Falhou** ou **Pronta**. Uma cena que espera por você, que está sendo feita ou que falhou leva um ponto antes da palavra, na tabela, na galeria e no nome da etapa na faixa de etapas, que também diz quantas esperam. Escolha uma cena para vê-la inteira; ↑ e ↓ percorrem as cenas, e Enter usa a nova imagem de uma cena em revisão.

A barra acima das cenas traz, do começo, [Todas ou pendentes](#filter), [Tabela, galeria ou leitura](#view) e as ações da etapa: **Planejar de novo** e o próximo passo da etapa (**Gerar N imagens**, por exemplo), cada um com o seu [preço](costs.md#cost-line). Numa janela estreita **Planejar de novo** aparece só como o ícone e o preço, e o que fica ao lado de um preço vai para a dica do botão; antes disso, o filtro, as visualizações e a **IA** ocupam menos espaço para as ações manterem o nome. A revisão da IA do que a etapa fez é o botão **IA** da mesma barra ([Revisões da IA](ai-reviews.md)). O que a etapa tem a dizer (as cenas estão desatualizadas, algumas estão em outro estilo) fica na [linha de avisos](projects.md#attention) do vídeo, acima da barra.

Quando o Bardo planejou ou desenhou as cenas ao [adiantar](run-ahead.md#unseen) o vídeo, um olho marca cada cena cuja imagem você ainda não olhou, e a cena escolhida e cada retrato dizem **Não visto**. A [linha de avisos](projects.md#attention) diz que o próprio plano não foi visto, até você marcar como visto ou mudar uma cena.

<a id="view"></a>
## Tabela, galeria ou leitura

Acima das cenas, **Tabela**, **Galeria** e **Leitura** escolhem como elas aparecem, aqui e na etapa [Clipes](clips.md), em todos os vídeos:

- **Tabela**: uma linha por cena, com o número, a imagem, a narração em cima do prompt da imagem, o tempo, e a imagem, o clipe, o modelo e o custo em colunas, depois o estado. A linha escolhida fica em destaque. As linhas rolam embaixo dos nomes das colunas, e o menu de ajuda (o **?** do cabeçalho) diz o que as teclas fazem. Numa janela estreita demais para todas as colunas, elas saem da direita para a esquerda: primeiro o custo, depois o modelo, o clipe e a imagem, e nunca sobra uma delas sozinha; depois o tempo e, por último, o estado. O que saiu está na cena escolhida, ao lado da tabela.
- **Galeria**: uma imagem por cena, no formato do vídeo, com o número, o tempo (ou o estado, quando a cena espera por algo) e a narração embaixo. As imagens quebram de linha conforme a largura da janela. Na janela mais estreita a galeria dá lugar à tabela, e o botão dela avisa.
- **Leitura**: uma linha por cena entre linhas finas, lida de cima a baixo: o número em cima do tempo, a narração (duas linhas dela) sobre o prompt da imagem, o estado e uma imagem pequena no formato do vídeo. A cena que você escolhe não é uma linha: ela abre onde a linha estava, sobre um fundo mais claro, e traz tudo o que os detalhes trazem ao lado das outras visualizações: as imagens e os seus botões, o prompt, o lugar, o clipe, **Ajustar com IA** e os detalhes da geração. As imagens de um vídeo vertical ficam ao lado do resto. Numa janela a partir de 1200 px de largura as linhas ocupam a largura da página, as imagens de qualquer vídeo ficam ao lado do resto e, quanto mais larga a janela, mais coisas ficam lado a lado: o prompt ao lado da narração, e os detalhes da cena aberta em duas colunas. Escolher outra cena fecha essa e abre a outra; nenhum painel aparece ao lado das cenas. Com **Pendentes** ligado, uma cena escolhida que não tem mais nada a fazer continua aberta embaixo das linhas. Na janela mais estreita (menos de 720 px) a leitura dá lugar à tabela, e o botão dela avisa.

Na tabela e na galeria a cena escolhida abre ao lado das cenas; em todas as visualizações ↑, ↓ e Enter fazem o mesmo. Numa janela com menos de 960 px de largura a etapa abre só com as cenas: escolha uma, ou aperte **Detalhes da cena** na barra acima delas, e os detalhes ficam por cima do lado direito da tabela ou da galeria até você fechá-los. Quando a cena aberta tem uma imagem ou um clipe novo para decidir, esse botão vem em destaque e diz **Revisar a cena N**. A Bancada mostra a tabela, o Palco a galeria e o Caderno a leitura, a menos que você escolha outra. A escolha também está em [Configurações › Aparência](settings.md#scenes-view), onde **A do estilo da interface** deixa a decisão com o estilo da interface.

<a id="scene"></a>
## Uma cena

A cena escolhida abre em seções, embaixo do número e do tempo: a imagem (a atual e a nova lado a lado enquanto uma espera revisão, com **Usar a nova imagem** e **Manter a atual** embaixo), a **narração** que ela cobre, o **prompt de imagem**, o lugar, as pessoas e os objetos, e **Ajustar com IA**. Em Cenas, uma cena que pode ter clipe diz como ele está numa linha com **Abrir em Clipes**; em Clipes, a imagem tem **Abrir em Cenas**. **Editar prompt** muda o que o próximo desenho mostra (até 4.000 caracteres); uma cena cujo prompt você mudou ganha a marca **Editado**. Uma edição que você deixa sem salvar [fica com a cena](projects.md#unsaved), e, como a imagem é desenhada a partir do prompt salvo, os botões que a desenham esperam até você salvar ou cancelar a edição. **Detalhes da geração** diz qual modelo de IA desenhou a imagem, com quantos tokens e qual versão do modelo de prompts.

<a id="found"></a>
## Mídia encontrada no plano

Quando o [dossiê](dossier.md#media-pool) de um vídeo tem imagens ou filmagens aprovadas, ou [importações declaradas](dossier.md#declared-imports), **Planejar cenas** envia ao modelo de texto uma lista numerada delas (até 60: o que cada uma mostra, como a revisão de mídia escreveu, o título no acervo antes de uma revisão ou o nome do arquivo de uma importação declarada; se é imagem ou filmagem; a duração e o tamanho; e as entradas que ela ilustra) e pede que ele mostre uma peça onde ela mostra o que as palavras da cena dizem, e desenhe o resto. Sem essa mídia, e sem um fato confirmado no dossiê (veja **Reconstituição** abaixo), o plano é pedido exatamente como antes. Uma cena de mídia encontrada mostra aquele arquivo como ele é: nunca é desenhada, nunca é [animada](clips.md#animate), nunca serve de referência para desenhar outra cena e não custa nada, então a [estimativa](projects.md#mode) a conta como gratuita.

**O que mostra**, na cena escolhida de um vídeo que não é anúncio, alterna entre **Desenhada** e **Mídia encontrada**. **Escolha a mídia que ela mostra** lista a mídia encontrada e as importações declaradas do vídeo; trocar mantém o que cada uma tinha, então uma cena desenhada de novo mostra o desenho dela, e de mídia encontrada de novo mostra a mídia dela. Uma importação declarada que uma cena encontrada mostra não pode ser removida do dossiê até essa cena ser desenhada ou mostrar outra mídia; uma cena cuja mídia sumiu mesmo assim passa a ser desenhada até você escolher outra peça.

- **Filmagem** toca sem som pelo tempo da cena, a partir do ponto de entrada: **Toca a partir de** é um controle deslizante sobre a filmagem. Quando o que sobra da filmagem depois do ponto de entrada é mais curto que a cena, o corte a desacelera dentro do [limite de esticamento](clips.md#stretch) do canal (como era quando a filmagem foi posta) e, além desse limite ou quando os clipes do canal não esticam, congela o último quadro; a cena diz qual dos dois. Mova o início para antes, ou escolha uma filmagem mais longa.
- **Combinar com o visual da mídia encontrada vizinha**, numa cena desenhada ao lado de mídia encontrada cuja revisão escreveu uma linha de visual, diz ao próximo desenho dela como essa mídia parece (a linha que a [revisão de mídia](dossier.md#media-review) escreveu sobre ela), para o corte não dar um salto. O estilo do vídeo continua valendo, e esse desenho nunca é usado como referência de visual para outras cenas.
- **Reconstituição**, num vídeo cujo dossiê usa *Fatos reais*, marca uma cena desenhada que mostra um acontecimento real ou uma pessoa real como foi. Quando o dossiê tem um fato confirmado, o plano marca essas cenas sozinho; você pode mudar a marca. Ela liga o [aviso de conteúdo sintético](uploading.md#disclosure), com o motivo.

Uma cena encontrada não tem [chat](#chat) nem clipe na etapa [Clipes](clips.md). Uma [ponte de IA](editor.md#bridge) ao lado dela só é oferecida a partir de mídia encontrada cuja licença permite alterações e que a revisão de mídia leu sem aviso de pessoa identificável ou menor, nunca de uma importação declarada que não seja sua; a ponte então recebe crédito como obra adaptada dessa mídia.

<a id="composed"></a>
## Cenas compostas

Uma **cena composta** é uma cena que o próprio Bardo desenha, no seu computador, a partir do que o formulário dela guarda: um título, um número em destaque, uma comparação em barras, uma lista em ordem, uma linha do tempo, uma citação ou [um personagem do seu Mundo](#composed-character), no grafismo do canal. Compor não custa nada, não exige chave e o que você digita nunca vai para um modelo. O plano de cenas também pode [propor algumas](#composed-proposed). Essa cena nunca é desenhada pelo modelo de imagem, nunca é [animada](clips.md#animate) ("Feita pelo Bardo, nunca animada"), não tem [chat](#chat), e a [estimativa](projects.md#mode) a conta como gratuita.

**O que mostra** oferece **Composta** ao lado de **Desenhada** e **Mídia encontrada** ([mostrar](bardo:show/videos/scenes#scene-composed)); num anúncio, **Composta** fica entre os [tipos](#ad) da cena, e a cena avisa "A checagem de alegações não lê esta cena": um número na tela de um anúncio pode ser uma alegação, então confira você mesmo. Tornar uma cena composta e voltar atrás é grátis e não perde nada: o desenho que ela tinha e a composição que ela tinha voltam os dois.

O formulário começa pelo **Design**. Cada design pede os próprios campos, e trocar de design mantém o que você digitou nos campos que eles têm em comum:

| Design | O que você digita |
| --- | --- |
| **Título** | Um título e, se quiser, um subtítulo |
| **Número em destaque** | O número em algarismos (o Bardo nunca o arredonda, e o agrupa como o idioma do vídeo escreve números), o que vem antes dele, a unidade, uma linha embaixo e se ele conta a partir do 0 |
| **Comparação** | De duas a seis barras, cada uma com um rótulo e um número, numa só unidade |
| **Lista em ordem** | De uma a sete linhas, numeradas ou não, contando até o 1 se quiser |
| **Linha do tempo** | De dois a oito acontecimentos, cada um com uma data e o que aconteceu |
| **Citação** | A citação, quem disse e quem era |
| **Personagem** | Quem é, as poses e, se quiser, um título e até três linhas ([mais](#composed-character)) |

Uma nota de rodapé (uma data, uma fonte, uma estimativa) cabe em todos os designs. Um campo que não pode ser guardado diz o motivo embaixo dele (longo demais, um caractere que o grafismo não desenha, mais de uma linha, um número com separador de milhar), e **Salvar** não guarda nada enquanto algum campo não estiver certo: o formulário nunca salva o que a cena não conseguiria compor.

O que você fez no formulário e não salvou [fica com a cena dele](projects.md#unsaved), inclusive os campos que ainda não estão certos: veja outra cena ou outro vídeo, ou feche o Bardo, e o formulário está como você deixou, marcado como **Não salvo**. O que você digitou num design de que saiu também fica guardado, e uma linha embaixo do formulário diz em qual. O clipe da cena, o render e as checagens seguem o que você salvou por último. Enquanto uma cena que ainda não é composta tem um formulário assim, os botões que desenhariam, animariam ou escreveriam essa cena esperam você salvar ou cancelar. Escolha outro tipo para a cena e o formulário espera, num aviso, até você escolher **Composta** de novo.

**Entra em** faz um elemento entrar numa palavra da narração: **Escolher palavra** e clique na palavra, na narração da cena. As deixas nunca voltam, então as palavras antes da deixa de um elemento anterior não são oferecidas. **Com a cena** tira a deixa; os elementos sem deixa entram com a cena, um pouco depois um do outro. Quando a narração muda e a palavra se move, o elemento acompanha; uma deixa cuja palavra sumiu mostra **Escolha a palavra de novo**. Quando um elemento ainda estaria se movendo no fim da cena, ele entra antes, e numa cena curta demais para isso ele já aparece no lugar desde o primeiro quadro: um número na tela nunca é cortado no meio da contagem.

**Fonte no dossiê** indica de qual entrada vem um valor; as entradas que têm um número aparecem primeiro. A conferência que o próprio Bardo faz de cada número, data e citação contra as entradas confirmadas do [dossiê](dossier.md) é grátis, lê o que a cena guarda depois de salva e não trava nada: um valor que nenhuma entrada confirmada sustenta, um cuja entrada é um mito mostrado como fato, ou um que a entrada não diz, é sinalizado no formulário, como **Valores sinalizados** na etapa e como [aviso](render.md#gates) na revisão do render.

A prévia mostra o último quadro da cena, com todos os elementos no lugar, conforme o formulário muda; **Reproduzir** abre o clipe da cena depois que o Bardo o fez. Esse último quadro é também a imagem da cena onde quer que as cenas sejam listadas: aqui, em [Clipes](clips.md) e no [editor](editor.md). O Bardo faz esse clipe sozinho, de graça, sempre que a cena muda; a etapa conta as cenas **A compor**, e **Compor agora** faz as que esperam ou foram interrompidas ([mostrar](bardo:show/videos/scenes#compose-now)).

Uma [versão](#place) em outro idioma copia as cenas compostas com os textos como foram escritos, marcadas **Texto no idioma de origem** até você escrevê-los no idioma da versão e salvar o formulário; a narração da versão leva cada deixa para a palavra no mesmo lugar e, onde a palavra é outra, a cena fica marcada com **Confira as deixas** até o formulário ser salvo. Uma composição feita por um Bardo mais novo toca como foi feita e não oferece nada para editar.

<a id="composed-character"></a>
## Um personagem em uma cena composta

O design **Personagem** mostra um personagem do seu [Mundo](world.md#poses) de pé na cena: as poses mudam nas palavras que você escolhe, e a boca acompanha a narração. Ele precisa de um personagem com a primeira pose da [folha de poses](world.md#poses) em uso; outras poses e as bocas podem vir depois. Sem nenhum pronto, o formulário avisa e um botão abre o Mundo, onde se desenha uma. Mostrar é de graça: só desenhar a folha é pago, uma vez.

- **Quem** lista os personagens com uma pose em uso, do projeto e da [Biblioteca global](global-library.md), primeiro os de [Quem aparece](#who-appears). **A folha de poses** aparece quando o personagem tem mais de uma, cada uma com o visual dela. **Desenhado em outro estilo** quer dizer que a folha não está no estilo deste vídeo: use a que está, ou desenhe-a no Mundo. Mudar o estilo do vídeo nunca muda uma cena sozinho.
- **Poses**: a primeira aparece desde o início, e **Adicionar uma pose** coloca até mais cinco, cada uma em uma palavra. Uma pose fica na tela por pelo menos meio segundo, então uma sem tempo sobrando não aparece, e o formulário avisa. Uma pose que a folha não tem mostra a primeira no lugar.
- **Como fica em cena**: à esquerda ou à direita do texto. Em um vídeo vertical, ou sem texto, fica no meio. **Virar para o outro lado** espelha o desenho. **A boca acompanha a voz** abre e fecha a boca com a narração; desligue quando quem fala é outra pessoa. Uma pose marcada **Sem boca** a mantém fechada.
- **Atrás**: o grafismo do canal, ou a imagem mantida de um lugar do seu Mundo. Quando o lugar ganha uma imagem mais nova, a cena fica com a que tem até você trocar.
- **Título e linhas**: um título e até três linhas ao lado, todos opcionais, cada um na própria palavra.

Manter uma pose ou boca nova no Mundo compõe de novo, de graça, as cenas que a mostram; o Mundo diz quantas antes de você mantê-la. Um vídeo publicado ou exportado fica com as imagens com que saiu. Quando uma imagem não existe mais ou o arquivo dela não pode ser lido, a cena mantém o clipe que tem e diz o que falta; se ela precisa de um novo clipe, o vídeo não pode ser renderizado até a imagem voltar, você escolher outra ou a cena mostrar outra coisa.

A boca é desenhada para as palavras que a cena tem. Se você afastar o clipe e a narração um do outro no [editor](editor.md), o inspetor e a [revisão do render](render.md#gates) dizem **A boca não acompanha a voz aqui**.

<a id="composed-proposed"></a>
## Cenas compostas que o plano propõe

Com **Propor cenas compostas** ligado no [grafismo do canal](channels.md#graphics), ou nas configurações de um [vídeo avulso](projects.md#graphics), **Planejar cenas** pode voltar com algumas cenas já compostas: onde a narração traz um número, uma data, uma lista em ordem ou uma citação, ou abre um capítulo. O pedido é de no máximo uma em cada três, e nunca duas seguidas. O plano de um anúncio nunca as propõe.

O Bardo confere cada uma antes de ficar com ela. Um número precisa estar em algarismos na narração da cena ou na entrada confirmada do [dossiê](dossier.md) que ela cita, e uma citação precisa estar lá palavra por palavra. Um número dito por extenso, um que não está em nenhum dos dois, um texto longo demais para o design: essa cena volta como **Desenhada**, com o prompt de imagem dela, e você ainda pode torná-la composta à mão. O Bardo nunca arredonda, encurta ou reescreve o que o plano escreveu.

Ele não sabe se um número foi usado para a coisa certa, nem se uma citação foi dada à pessoa certa, então leia cada uma. As cenas são compostas de graça assim que o plano é salvo, abrem no mesmo formulário das que você faz e voltam a **Desenhada** com um clique: cada uma guarda o prompt de imagem que o plano escreveu para ela.

O plano também pode colocar [um personagem seu](#composed-character) de pé em uma cena que fala com quem assiste: uma abertura, uma virada na história, uma pergunta, um comentário. Escolher o personagem em [Quem aparece](#who-appears) é o que o oferece ao plano, desde que a [folha de poses](world.md#poses) dele no estilo do vídeo tenha duas poses ou mais em uso; sem isso, nada muda no plano. Essa cena conta entre as de uma em cada três. O plano escolhe as poses, as palavras em que elas mudam e, se quiser, um título e até três linhas, conferidos como qualquer outro texto. O Bardo põe atrás a imagem mantida do lugar onde a cena acontece, quando é um lugar escolhido do seu Mundo com uma imagem no estilo do vídeo. O plano nunca espelha o personagem, e sempre faz a boca acompanhar a voz: desligue isso no formulário quando quem fala é outra pessoa. Uma pose que a folha não tem faz a cena voltar como **Desenhada**; uma pose seguinte cujas palavras a narração não diz fica de fora.

Com um dossiê, até 60 das entradas confirmadas vão com o pedido, numeradas, para um valor poder citar a sua; o plano já as lia. O plano custa um pouco mais, e a estimativa conta isso. Uma narração longa é planejada sem cenas compostas, para a resposta ainda caber: acima de cerca de 165 cenas (uns 11 minutos de frases curtas) com o Claude ou a OpenAI, e de cerca de 80 cenas (mais de 5 minutos) com o Google, cujas respostas são menores.

<a id="custom"></a>
## Cenas livres

Uma **cena livre** é um desenho que se move, feito só para uma cena: uma manivela que gira um pistão, linhas que se cruzam onde devem, uma fila que cresce enquanto você fala. Ela serve para o que nenhum design de uma [cena composta](#composed) desenha. Um modelo de texto a escreve, um navegador deste computador a filma, e o clipe toca no corte. Ela nunca é desenhada pelo modelo de imagem, nunca é [animada](clips.md#animate) ("Escrita para esta cena, nunca animada") e não tem [chat](#chat). Escrever uma é pago; filmar é grátis.

**Livre** ([mostrar](bardo:show/videos/scenes#scene-custom)) fica ao lado de **Composta** em **O que mostra**, em todo vídeo que não é anúncio. Ela precisa de um [navegador que passe em um teste](custom-scene-settings.md); enquanto nenhum passa, não pode ser escolhida e diz o que fazer. Tornar uma cena livre e voltar atrás guarda tudo o que ela tinha.

1. Escreva **O que deve mostrar**: de uma a três frases sobre o que se vê e o que cada parte faz enquanto a cena é narrada. Ela não consegue desenhar mapas, bandeiras, logos nem pessoas reais.
2. Leia quanto custa: o valor de costume e o máximo. O máximo conta duas correções. Quando a [Revisão por IA](ai-providers.md#checks) indica outro modelo, a linha diz quem confere, e os dois entram na conta.
3. **Escrever** começa. **Guardar para depois** a deixa como **A escrever**: **Escrever cenas livres (n)**, no topo, escreve depois todas as que esperam, uma de cada vez.

O modelo recebe o que a cena deve mostrar, a narração dela palavra por palavra, as fontes e as entradas confirmadas do [dossiê](dossier.md), e escreve uma página. O Bardo lê a página, tira seis quadros dela e os manda conferir: o que está desenhado é verdade, está tudo no lugar, legível e na hora certa? O que está errado é corrigido, no máximo duas vezes. A cena então mostra **quem a escreveu**, quem conferiu os quadros quando é outro modelo, e com quantas correções. A primeira versão é usada na hora; toda versão seguinte espera por você.

**Nada além dessa conferência e dos seus próprios olhos diz se um desenho é verdadeiro.** Uma roda pode girar para o lado errado e parecer certa. Reproduza cada cena livre antes de publicar.

| Estado | O que ela espera |
| --- | --- |
| **A escrever** | **Escrever** |
| **Escrevendo** | Nada: o painel diz a etapa, e **Parar** encerra |
| **Parada** | A escrita acabou antes do veredito. **Continuar** paga só o que falta, e mostra quanto é antes. Quando uma resposta se perdeu, avisa que o provedor pode cobrar duas vezes por ela. Se você mudou desde então o que a cena deve mostrar, uma linha diz quais palavras **Continuar** ainda segue; **Escrever do zero** usa as novas |
| **A filmar** | Nada: o Bardo a filma sozinho, de graça. **Filmar agora** recomeça depois de uma parada |
| **Não filmada** | O clipe dela não pôde ser feito: a cena diz por quê, e **Manter este clipe** fica com o que ela tem |
| **Palavras mudaram** | A narração mudou. **Filmar com as novas palavras** é grátis; se a cena mostra um texto ou número que mudou, peça uma mudança |
| **Revisar** | Uma nova versão espera: **Usar a nova** ou **Manter a atual** |

**Pedir uma mudança** diz com as suas palavras o que deve ser diferente, com a estimativa mostrada antes. A nova versão espera ao lado da que está em uso. **Escrever do zero** recomeça a partir do que a cena deve mostrar.

O que você digita e não envia [fica com a cena dele](projects.md#unsaved), marcado como **Não salvo**: o que uma cena deve mostrar e uma mudança que você está pedindo. A mudança é da versão para a qual você a digitou. Ela acompanha essa versão quando **Usar a nova** a coloca na cena, e um aviso guarda o texto, para copiar ou descartar, quando a versão some. Enquanto o que uma cena deve mostrar tem edições, **Escrever cenas livres**, **Continuar** e **Escrever a mudança** esperam você guardar, escrever ou cancelar, e também desenhar, animar e o chat numa cena para a qual você acabou de escolher **Livre**. **Escrever cenas livres** também espera por uma mudança que você não enviou numa cena que ela escreveria. Uma mudança enviada volta ao campo se o trabalho dela parar antes de a escrita começar. Escolha outro tipo por cima de uma cena livre nova e o texto espera, num aviso, até você escolher **Livre** de novo.

**Quando não dá certo** depois da segunda correção, ou o modelo diz que não consegue desenhar, nada mais é pago. Uma cena escrita pela primeira vez volta ao que era antes, e a tentativa fica nela com os quadros e o que estava errado: **Usar assim mesmo**, **Pedir uma mudança** ou **Descartar**.

Novos tempos das mesmas palavras, ou novas cores no [grafismo](channels.md#graphics) do canal, filmam o clipe de novo, de graça. Uma página feita por um Bardo mais novo toca e não pode ser editada.

<a id="custom-checks"></a>
## O que conferir em uma cena livre

- **Confira esta cena** lista o que as conferências gratuitas do próprio Bardo acharam na versão em uso: texto fora da área livre, texto em cima de texto, texto pequeno demais para o celular, algo ainda se movendo quando a cena acaba, um primeiro meio segundo vazio, um número sem origem. Nada é bloqueado.
- **Números na tela** lista cada número com de onde quem escreveu diz que ele vem: a narração, uma entrada do dossiê, ou **Não vem do roteiro** para a marca de um eixo ou uma contagem. Em um vídeo cujo dossiê usa *Fatos reais*, um número que nenhuma entrada confirmada sustenta é sinalizado aqui, na contagem da etapa e na [revisão da renderização](render.md#gates), como em uma cena composta. Ninguém confere se uma barra tem a altura do número dela além da conferência dos quadros e de você.
- **O texto da página** é o que o modelo escreveu, para ler e copiar. Não dá para editar aqui.

Uma [versão](#place) em outro idioma leva a cena com os textos no idioma de origem, e avisa: peça uma mudança para tê-los no idioma da versão.

Com **Propor cenas livres** ligado no [grafismo do canal](channels.md#graphics) ou nas [configurações de um vídeo avulso](projects.md#graphics), **Planejar cenas** pode pedir algumas, no máximo uma cena em cada cinco e nunca duas seguidas. Vem desligado até você ligar. O plano não escreve nenhuma: cada uma chega como **A escrever**, com o que deve mostrar para você ler e mudar, e volta a **Desenhada** com um clique.

<a id="3d"></a>
## Cenas 3D

Uma **cena 3D** é desenhada pelo [Blender](3d-scene-settings.md) neste computador, de graça: um **mapa em relevo** de um lugar real, um **modelo 3D** que você traz ou uma [cena escrita](#3d-written), cuja escrita é paga. O clipe dela toca no corte. Ela nunca é desenhada pelo modelo de imagem, nunca é [animada](clips.md#animate) ("Desenhada neste computador, nunca animada") e não tem [chat](#chat). Nenhuma imagem de um mapa ou do seu modelo 3D vai para um modelo de IA; três quadros de uma cena escrita vão, para serem conferidos.

**3D** ([mostrar](bardo:show/videos/scenes#scene-three-d)) fica ao lado de **Livre** em **O que mostra**, em todo vídeo que não é anúncio, depois que um Blender [passou no teste](3d-scene-settings.md#test). Tornar uma cena 3D e voltar atrás guarda tudo o que ela tinha. Preencha o formulário, **Salvar**, e desenhe:

- **Desenhar** faz o clipe em tamanho cheio. O tempo é dito antes: minutos em uma placa de vídeo, muitas vezes horas no processador.
- **Versão rápida** tem metade do tamanho e sai bem antes, para avaliar o movimento. Ela toca no corte, e a [revisão da renderização](render.md#gates) a lista até você desenhar a cena em tamanho cheio.
- **Desenhar cenas 3D (n)**, na barra, desenha todas as que esperam, uma de cada vez.

Nada que leve minutos começa sem você pedir, ou sem chegar a vez dela em um [adiantamento](run-ahead.md) que você começou. Enquanto o Blender desenha, a cena diz o quadro e o tempo que falta. Cancelado, ou interrompido ao fechar o Bardo, um desenho continua do último quadro bom.

| Estado | O que ela espera |
| --- | --- |
| **A preparar** | Um lugar e o terreno dele, ou um modelo 3D que o Blender já olhou |
| **A desenhar** | **Desenhar** ou **Versão rápida** |
| **Não desenhada** | O Blender parou: a cena diz se a falha é dela ou do Blender |
| **Escrevendo** | Nada: o Bardo escreve os nomes em segundos, sem o Blender |
| **Palavras mudaram** | A narração mudou, e uma palavra que a cena espera agora é outra. **Usar estas palavras**, ou escolha de novo |
| **A escrever**, **Escrevendo**, **Parada**, **Revisar** | Só em uma [cena escrita](#3d-written) |
| **Rápida** | Ela toca. Desenhe em tamanho cheio antes de publicar |

Um clipe fica desatualizado quando muda algo que ele desenha. **Manter este clipe** fica com o que ela tem mesmo assim. Palavras que mudam até 0,2 segundo de lugar em uma nova narração não mudam nada. Os nomes, as palavras deles e a fonte são escritos sobre o desenho, então mudá-los nunca desenha a cena de novo.

O que você digita e não salva [fica com a cena dele](projects.md#unsaved), marcado como **Não salvo**. Uma [versão](#place) em outro idioma leva a cena com os nomes como estavam, marcados como **Texto no idioma de origem**.

<a id="3d-map"></a>
## Mapas em relevo

**Mapa em relevo** desenha o terreno real de um lugar, com as montanhas e o mar dele.

1. **Centro**: uma cidade, montanha, rio, mar ou país. A lista está dentro do Bardo, e nada do que você digita ali é enviado. Uma latitude e longitude, como `36.1, -112.1`, também serve.
2. **Largura, em km**, de 5 a 1.500: cerca de 30 mostra uma cidade, 60 uma montanha, 400 uma região.
3. **Buscar o terreno** ([mostrar](bardo:show/videos/scenes#scene-three-d-ground)) baixa uma vez as alturas dessa área, de 1 a 8 MB, do acervo público Terrain Tiles na Amazon. [A Amazon vê o seu endereço e a área](privacy.md#shared). Daí em diante o mapa é desenhado sem internet, e o terreno viaja com o pacote do vídeo.

O mapa aparece então **visto de cima**, desenhado pelo próprio Bardo, antes de qualquer Blender. Sobre ele vão:

- **Nomes**, até 6, e uma **rota** de 2 a 12 pontos: digite um lugar, ou selecione **Marcar no mapa** e clique nele. Cada um entra em uma palavra da narração, ou com a cena. O mapa de cima mostra mais chão do que o vídeo: um lugar fora da imagem na hora de aparecer avisa.
- **Água**, de 1 a 1.000 m acima do mar de hoje. Ela enche todo o terreno abaixo desse nível, ligado ao mar ou não: é um retrato de altura, **não uma previsão de inundação**.
- **Altura desenhada**, de como é até 10 vezes. Acima da altura real a cena avisa: diga isso no vídeo também quando a altura importar.
- **Câmera**: aproximar voando, girar em volta, seguir a rota, ou olhar de cima e depois ao longe.

Fronteiras, ruas e imagens de satélite não são desenhadas. Em um vídeo cujo dossiê usa *Fatos reais*, um nome ou nível com um número que nenhuma entrada confirmada sustenta é sinalizado, como em uma [cena composta](#composed). O crédito de cada levantamento de onde veio o terreno entra sozinho nos [créditos do post](uploading.md#credits). Confira um mapa como confere um fato: o Bardo sabe as alturas, não se este é o lugar de que a sua história fala.

Com **Propor mapas em relevo** ligado no [grafismo do canal](channels.md#graphics) ou nas [configurações de um vídeo avulso](projects.md#graphics), **Planejar cenas** pode propor alguns, no máximo uma cena em cada cinco e nunca duas seguidas. O plano diz o nome do lugar e a largura; o Bardo acha as coordenadas na lista dele. Cada um chega como **A preparar**, sem nada buscado nem desenhado.

<a id="3d-model"></a>
## Modelos 3D

**Modelo 3D** mostra um objeto de um arquivo seu: **GLB** ou **USDZ**, até 200 MB. O Bardo lê o arquivo antes de o Blender abrir, e recusa `.blend`, OBJ, FBX, STL e PLY dizendo por quê: exporte como GLB, com tudo embutido.

1. **Escolher um modelo 3D…**, e declare [com que base](dossier.md#declared-imports) você pode mostrá-lo. A linha de crédito e o aviso dele vão com o post. Um que não é seu conta como material reaproveitado.
2. O Blender o olha por alguns segundos, e a cena mostra como ele fica, com os triângulos e o tamanho real. Com menos de 1 cm ou mais de 100 m, quase sempre foi feito em outra unidade; o Bardo enquadra pelo contorno, então o desenho sai igual.
3. Escolha o **movimento** (a câmera gira em volta, ou se aproxima), onde ela **começa**, a **luz**, e se ele fica sobre um chão nas cores do canal.
4. Adicione até 4 **nomes**: **Marcar na imagem**, e clique no que cada um aponta. O nome acompanha esse lugar enquanto a câmera se move.

O modelo fica parado: a animação, as luzes e as câmeras dele ficam de fora. Em um vídeo cujo dossiê usa *Fatos reais*, ele liga o [aviso de conteúdo sintético](uploading.md#disclosure); um mapa em relevo não.

<a id="3d-written"></a>
## Cenas 3D escritas

**Cena escrita** ([mostrar](bardo:show/videos/scenes#scene-three-d-written)) serve para o que você não tem em arquivo: duas engrenagens que se encaixam, uma fechadura que abre, um planeta e as luas dele. Um modelo de texto escreve um pequeno programa só para esta cena, e o Blender a desenha. Escrever é pago; desenhar é de graça. Ela é a irmã 3D de uma [cena livre](#custom), e é escrita, conferida e mudada do mesmo jeito.

1. Escreva **O que deve mostrar**: de uma a três frases sobre os objetos que aparecem e o que cada parte faz enquanto a cena é narrada. Formas simples saem melhor. Ela não mostra palavras escritas, mapas, pessoas, animais nem logotipos: uma cena [composta](#composed) ou livre mostra texto.
2. Leia o custo: quanto costuma dar e o máximo a que pode chegar. O máximo conta duas correções.
3. **Escrever** começa. **Guardar para depois** a deixa como **A escrever**, e **Escrever cenas 3D (n)**, no alto, escreve todas as que esperam.

O Blender desenha **três quadros**, que são enviados para conferência: é o que você pediu, inteiro na imagem e iluminado? O que está errado é corrigido, no máximo duas vezes. A cena então fica **A desenhar**, com os três quadros no painel: olhe para eles e, se concordar, use **Desenhar** ou faça uma **Versão rápida**. O clipe nunca é desenhado sem você, ou sem um [adiantamento](run-ahead.md) que você começou. Enquanto o Blender desenha uma cena, nenhuma outra é escrita: as duas coisas precisam do computador.

**Só essa conferência e os seus olhos dizem se o desenho é verdadeiro.** Uma engrenagem pode girar para o lado errado e parecer certa. Veja o clipe antes de publicar. Em um vídeo cujo dossiê usa *Fatos reais*, uma cena escrita liga o [aviso de conteúdo sintético](uploading.md#disclosure).

- **Pedir uma mudança** e **Escrever do zero** fazem uma nova versão, que espera em **Revisar** com os três quadros dela enquanto a que está em uso toca. **Usar a nova** a coloca na cena, ainda por desenhar. Enquanto o clipe dela não é desenhado, **Voltar à anterior** traz de volta a versão de antes, com o clipe que ela tinha.
- **Parada**: a escrita acabou antes do veredito. **Continuar** paga só o que falta. Quando foi o Blender que não conseguiu rodar, nada foi cobrado por isso, e o que já foi pago está guardado.
- **Quando não sai certa** depois da segunda correção, nada mais é pago, e a tentativa fica na cena com os quadros e o que estava errado: **Usar assim mesmo**, **Pedir uma mudança** ou **Descartar**.
- **Confira esta cena** lista o que as verificações gratuitas do Bardo acharam: uma imagem quase de uma cor só, nada que se mova, triângulos demais, que fazem o clipe demorar, uma cena lenta de montar. Nada é bloqueado.
- **O texto do programa** é o que o modelo escreveu, para ler e copiar. Não dá para editar aqui.

O programa roda [isolado dos seus arquivos e da internet](3d-scene-settings.md#isolation), e nunca onde o clipe é desenhado. Um que veio em um pacote de projeto ou em um backup só roda pela primeira vez quando você mesmo desenha aquela cena: **Desenhar cenas 3D** e um adiantamento passam por ela até lá. Quando o vídeo muda de formato, o clipe toca com barras; **Escrever do zero** faz uma no novo formato.

<a id="ad"></a>
## As cenas de um anúncio

As cenas de um [anúncio](brief.md) são planejadas a partir do modelo **Plano de cenas de anúncio** ([Modelos de prompt](templates.md)): uma cena por frase, de cerca de 2 a 4 segundos cada, a primeira mostrando o gancho e a última sendo o cartão final, sobre a chamada para ação. Cada cena de um anúncio tem um **tipo**:

| Tipo | O que mostra | Quem faz |
| --- | --- | --- |
| **Desenhada** | Uma imagem feita a partir do prompt da cena, como as cenas de qualquer vídeo | O modelo de imagem |
| **Produto em uso** | O produto sendo usado, a partir do prompt da cena e da foto do produto, [conferido por você](#product-check) | O modelo de imagem |
| **Foto do produto** | Uma das imagens do próprio produto, como ela é | O Bardo, de graça |
| **Composta** | Um título, um número, barras, uma lista, uma linha do tempo ou uma citação que você digita, ou um personagem do seu Mundo ([Cenas compostas](#composed)) | O Bardo, de graça |
| **Cartão final** | A [última imagem](#end-card) do anúncio, da chamada para ação até depois da última palavra | O Bardo, de graça, a partir de uma imagem do produto, do logo e das suas linhas; um cartão de texto quando o produto não tem imagem |

Os tipos que um plano pode usar dependem das [imagens](products.md#pictures) do produto: uma foto do produto exige uma imagem, e o produto em uso exige uma **Foto**, porque uma **Tela** só é mostrada como ela é. Um produto sem imagem recebe cenas desenhadas e um [cartão final](#end-card) de texto. O modelo de texto é avisado de quais tipos pode usar e, por número, de quais imagens o produto tem; um tipo que o produto não permite volta como cena desenhada, e uma foto do produto que cita uma imagem que o produto não tem mostra a primeira. Quando o produto tem imagem, o plano é pedido de modo que o produto esteja na tela quando a narração citar o nome dele, com pelo menos uma foto do produto.

O próprio Bardo compõe a foto do produto, no seu computador, assim que o plano é salvo: a imagem do produto, inteira, sobre um fundo liso numa cor tirada da imagem ([a aparência](#shot-look) você pode mudar), 1080 × 1920 num vídeo vertical e 1920 × 1080 num vídeo largo. A imagem é redimensionada para caber e nunca é esticada, cortada nem redesenhada, e fica onde nem o movimento do corte nem uma legenda a cobre. Compor não custa nada e não exige chave, e a imagem do produto nunca vai para um modelo de imagem ou de vídeo a partir de uma foto do produto. Uma imagem composta nunca é animada ([Clipes](clips.md#animate)), nunca serve de referência para desenhar outra cena, não é oferecida como cenário de uma tomada atuada e, no editor, [só recebe zoom](editor.md#motion).

**Tipo de cena**, na cena escolhida, muda o que ela é, entre os tipos que o produto permite; **Cartão final** só aparece na última cena. Uma cena que vira foto do produto é composta na hora, e **Imagem do produto** escolhe qual das imagens do produto ela mostra, numeradas como no produto. Quando essa imagem é pequena para o quadro, a cena avisa: ampliada, ela pode ficar sem nitidez. Uma cena que volta a ser **Desenhada** retoma o desenho que tinha; se nunca teve um, nada é desenhado até você pedir em **Gerar N imagens**, que mostra o custo antes. Quando o vídeo muda de formato, as imagens compostas deixam de servir e aparecem como **A compor**: **Compor fotos do produto** (ou **Compor imagem**, na cena) faz essas imagens de novo, de graça, e **Gerar N imagens** as faz junto com os desenhos. Uma cena cuja imagem foi removida do produto avisa e fica com a imagem que tem; quando essa imagem precisa ser feita de novo, a cena falha até você escolher outra imagem ou outro tipo para ela. Um render no outro formato (um anúncio longo publicado numa rede 9:16, ou o contrário) mostra a imagem composta inteira, com faixas.

A [estimativa](projects.md#mode) do vídeo conta as cenas compostas como gratuitas. Antes de o anúncio ter um plano, ele é estimado com uma cena a cada 3 segundos, das quais o cartão final é gratuito, e mais duas fotos do produto quando o produto tem imagem.

<a id="product-check"></a>
## O produto em uso

Uma cena de **Produto em uso** é desenhada com a primeira **Foto** do produto como referência, logo depois dos retratos das pessoas da cena e antes das outras tomadas do vídeo, junto com a aparência do produto (da ficha dele) e uma frase fixa: manter o formato, as cores, o rótulo e as proporções do produto exatamente como na foto. Uma **Tela** nunca vai para um modelo: um produto cujas imagens são todas telas não tem cena assim, e as cenas desenhadas mostram telas ilegíveis. Uma cena que virou **Produto em uso** com um desenho feito sem a foto aparece como **A gerar**, e **Gerar N imagens** a desenha de novo com a foto, depois de mostrar o custo.

Toda imagem do produto em uso espera a sua conferência: a cena mostra **Conferir produto**, e o inspetor a mostra ao lado de **O produto de verdade**. Compare formato, cores, rótulo e proporções:

- **Está igual** confere a imagem. Só então a cena é animada em [Clipes](clips.md#product-check), e só então o vídeo pode ser [renderizado](render.md#gates).
- **Desenhar de novo** desenha uma imagem nova, paga, com a estimativa; a nova espera a revisão e depois a própria conferência.
- **Usar a imagem real** torna a cena uma [foto do produto](#ad), composta a partir da imagem do próprio produto, de graça.

O Bardo não julga a semelhança: a conferência é sua, a olho. Uma imagem desenhada de novo e usada perde a conferência. Uma cena esperando conferência bloqueia só o próprio clipe e a renderização, nunca as cenas ao redor. Num produto do tipo *ideia*, a referência é a [imagem de conceito](products.md#concept) mantida, um desenho: o inspetor a chama de **Imagem de conceito**, pergunta se o produto está igual a ela e oferece **Usar a imagem de conceito no lugar**.

<a id="shot-look"></a>
## A aparência de uma foto do produto

Uma foto do produto (e o [cartão final](#end-card)) tem controles próprios abaixo de **Tipo de cena**. No cartão final, a imagem fica no espaço que o texto deixa, então **Posição** não aparece, e um cartão de texto tem só o fundo. Escolher um layout, uma posição ou um fundo compõe a imagem de novo, no seu computador, de graça; só desenhar um fundo novo é pago.

- **Layout**, quando a imagem oferece mais de um:
  - **Cartão**: a imagem com cantos arredondados. Toda imagem pode ser um cartão.
  - **Recortado**: uma **Foto** de fundo transparente (um PNG com transparência, ou uma foto cujo [recorte](products.md#cutout) você guardou) fica em pé sobre o fundo, com uma sombra suave. É o que uma foto assim recebe de início. Qualquer outra foto aparece como cartão: **Recortar**, logo acima de **Layout**, recorta o produto dela no seu computador, de graça, e mostra o recorte ao lado do cartão para você escolher.
  - **Aparelho**: uma **Tela** dentro de um contorno simples desenhado pelo Bardo: um celular para uma tela alta, uma janela de navegador para uma larga ou quadrada, sem marca de fabricante. É o que uma tela recebe de início.
- **Posição**: **Esquerda**, **Centro** ou **Direita** dentro do espaço que o quadro deixa. As margens e a faixa da legenda ficam livres, e o produto continua na tela no zoom mais forte.
- **Fundo**:
  - **Da imagem**: um tom escuro ou claro da própria cor da imagem, como no início.
  - **Cor**: um dos tons da imagem, branco ou preto. Escolha uma segunda cor em **Degradê até** para um degradê entre as duas, e a direção: de cima para baixo, da esquerda para a direita ou diagonal. Escolher de novo a primeira cor em **Degradê até** deixa uma cor só.
  - **Desenhar um fundo** pede ao gerador de imagens uma superfície ou um cenário vazio no [estilo](#style) e no formato do vídeo, sem produto, texto ou logo. Ele não vê nenhuma imagem do produto e só fica sabendo que tipo de produto é. Custa uma imagem de cena: o botão diz quanto isso custa, conta para o [teto](projects.md#mode) do vídeo e aparece em Custos como **Fundo de foto do produto**. O fundo novo espera por você em **Novo fundo para revisar**: **Manter e usar** põe esse fundo atrás desta cena, **Descartar** apaga. Enquanto um espera, **Desenhar um fundo** espera também. Os fundos mantidos aparecem em **Fundos desenhados** para toda foto do produto do projeto e não custam mais nada; escolha um para mostrá-lo. **Descartar** abaixo de um fundo mantido o apaga, a não ser que uma foto do produto ainda o mostre.

Seja qual for a aparência, a imagem do produto só é redimensionada: nunca esticada, cortada ou redesenhada. Uma imagem composta antes de existir aparência aparece como **A compor** e é feita de novo, de graça, em **Compor fotos do produto**.

<a id="end-card"></a>
## O cartão final

A última cena de um anúncio é o cartão final, feito como uma [thumbnail](uploading.md#thumbnail) e nunca por um modelo: o fundo, a imagem do produto que a cena mostra (inteira, só redimensionada), o [logo](products.md#pictures) do produto quando ele tem um, e até três linhas desenhadas nas fontes do Bardo. Um produto sem imagem recebe um cartão de texto, com o logo se tiver. Compor não custa nada e não exige chave, e nada disso é enviado para lugar nenhum. O editor fica no inspetor da cena, abaixo de **Tipo de cena**:

- **Título**: começa como a chamada para ação do briefing; digite o seu, com até 40 caracteres.
- **Segunda linha**: começa como o link ou @ do briefing, mantido como você digitar; até 60 caracteres, e pode ficar vazia. Um link mais longo começa sem os parâmetros e depois sem as últimas partes do caminho, para continuar funcionando. **Salvar cartão final** salva as duas linhas, e **Descartar alterações** volta às salvas; as outras escolhas salvam na hora e mantêm nos campos as linhas que você ainda não salvou.
- **Mostrar a oferta**: a linha de oferta só mostra a [oferta do briefing](brief.md), então, enquanto **Mostrar a oferta** estiver ligado, uma oferta nova lá aparece no cartão na hora. Sem oferta no briefing, não há linha de oferta, e uma oferta com mais de 60 caracteres fica de fora inteira em vez de ser cortada. O que você digita no cartão é seu: a [checagem de afirmações](script.md#claims) não lê esse texto.
- **Visual**: **Forte**, **Amarelo** ou **Faixa**, os visuais das thumbnails.
- **Texto**: **Acima da imagem** ou **Abaixo da imagem**; um cartão de texto põe as linhas no meio. As linhas diminuem para caber no lugar. **Logo**: **No canto** ou **Junto ao texto**. Todo lugar fica longe dos botões e das legendas das redes, em 9:16 e em 16:9.

O que é o cartão final aparece como uma frase do menu de ajuda, atrás do **?** do cabeçalho, enquanto o cartão é a cena escolhida; o que a segunda linha aceita aparece embaixo dela enquanto você está no campo, com **Mais no guia**. Toda mudança compõe o cartão de novo, de graça. Até lá, o inspetor diz **A imagem mostra um design anterior** e a cena mostra **A compor**: o vídeo não é [renderizado](render.md#gates) com um cartão antigo. O cartão é composto no formato em que o vídeo é cortado, e de novo quando ele muda.

No corte, o cartão aparece da primeira palavra da chamada para ação até 1,5 segundo depois da última palavra, e por pelo menos 2,5 segundos; a música continua por baixo, nenhuma legenda aparece sobre ele e ele [fica parado](editor.md#motion). Para desligar, faça da última cena outro tipo em **Tipo de cena**: o corte então termina com a narração. Voltar a cena para **Cartão final** traz o cartão de volta com o design que você salvou.

<a id="redraw"></a>
## Desenhar de novo

**Desenhar de novo** faz uma nova imagem a partir do prompt da cena, do lugar, das pessoas e das outras imagens do vídeo como estão agora. A nova imagem espera ao lado da atual: **Usar a nova imagem** a substitui, **Manter a atual** descarta a nova. Até você decidir, a cena mostra **Revisar** e a etapa diz quantas esperam.

A [revisão das imagens](ai-reviews.md#pictures) faz o modelo da sua revisão por IA olhar as imagens desenhadas. Uma cena com nota mostra **Para olhar**, e as notas ficam embaixo da imagem. É mais uma opinião: ela não desenha nem muda nada.

<a id="chat"></a>
## Ajustar com IA

**Ajustar com IA**, embaixo da imagem da cena, abre o chat da cena: ao lado da cena no inspetor, ou onde você escolheu em [Configurações › Aparência](settings.md#chat-placement) (um painel embaixo, ou uma caixa flutuante ao lado da cena). Escreva o que deve mudar, com suas palavras: *deixe a xícara da mesa branca*, *feche os olhos dela*, *luz mais quente*. O modelo de texto olha a imagem e a cena e responde com o que entendeu, no idioma do app:

- Quando o pedido é claro, ele propõe **Editar esta imagem**, com o preço da edição e a instrução em inglês que o modelo de imagem recebe. **Aplicar** edita a imagem atual e mantém todo o resto: a imagem vai para o modelo como referência, só com a mudança pedida.
- Quando não é (qual das duas xícaras?), ele pergunta, e você responde no chat.

Enviar paga só a resposta do modelo de texto, pelo preço em **Enviar**; nada é desenhado até você aplicar uma opção, e passando de um orçamento o Bardo pergunta antes, como em **Desenhar de novo**. A imagem editada espera ao lado da atual como toda [imagem nova](#redraw): **Usar a nova imagem** a substitui e põe a edição no prompt da cena, então desenhar a cena de novo a mantém; **Manter a atual** deixa a cena como estava, e a opção pode ser aplicada de novo. Uma opção proposta para uma imagem que a cena não mostra mais não se aplica: envie o pedido de novo. Enquanto uma imagem nova espera revisão, nenhuma opção se aplica: use-a ou mantenha a atual antes. O preço de **Aplicar** inclui, como o de **Desenhar de novo**, os retratos que a cena ainda não tem e que são desenhados antes.

Na etapa [Clipes](clips.md#chat) o mesmo chat ajusta o clipe da cena: uma edição do próprio clipe, um novo clipe com outro movimento, ou uma edição da imagem e um novo clipe dela. O chat fica com a cena enquanto o plano fica, também depois de [ajustá-lo](#fit) a uma nova narração; planejar as cenas de novo o leva embora. Um pedido digitado e não enviado [fica guardado](projects.md#unsaved): feche o chat ou abra outro vídeo, e um aviso na etapa leva você de volta a ele. Embaixo e flutuante, o chat acompanha a cena que você escolhe na grade ou na tabela, então sempre fala da cena do inspetor. As respostas seguem o [template](templates.md) **Chat da cena**. Uma cena que o Bardo compõe a partir da imagem do próprio produto (a [foto do produto de um anúncio](#ad)) não tem chat: nenhum modelo a altera.

<a id="cast"></a>
## Pessoas que voltam

Quando a mesma pessoa aparece em mais de uma cena (o chef, a detetive), o plano a lista uma vez com uma aparência fixa: sexo, idade, tom de pele, cabelo, porte e roupas. Antes de desenhar a primeira cena em que ela aparece, o modelo de imagem desenha o **retrato de referência** dela, e toda cena com ela é desenhada com esse retrato e essa aparência, para que mantenha o mesmo rosto de cena para cena. O retrato é cobrado como uma imagem de cena, e a estimativa o conta.

Uma cena que mostra alguém que volta lista essa pessoa em **Pessoas nesta cena** ([mostrar](bardo:show/videos/scenes#who-appears)), com o retrato. **Editar aparência** muda a descrição; o retrato deixa de corresponder a ela e sai, e a próxima cena desenhada com essa pessoa desenha um novo antes. **Desenhar retrato de novo** faz um novo retrato com a mesma aparência. Nos dois casos, as cenas já desenhadas mantêm a imagem, e o Bardo as marca: uma cena cuja imagem foi desenhada com um retrato mais antigo de alguém que aparece nela, ou sem o retrato dessa pessoa, mostra **Referência antiga** e diz isso quando você a escolhe, e a etapa conta essas cenas em **Cenas com um rosto ou objeto antigo**, também na etapa Clipes, para você ver isso antes de pagar para animar uma delas. **Desenhar todas de novo**, ali, desenha todas numa só tarefa, depois de mostrar quanto custa; cada imagem nova espera a revisão ao lado da atual. Enquanto uma imagem mostra um rosto antigo, as próximas cenas não são desenhadas a partir dela: só as imagens que batem com os retratos seguram as outras. Elas não contam como imagens que faltam, então **Gerar N imagens** não mexe nelas.

O Bardo não desenha uma cena sem o retrato de cada pessoa dela que volta no vídeo: a imagem seria paga e mostraria outro rosto. Quando um retrato não pode ser desenhado (o provedor recusa, por exemplo), a pessoa diz o motivo, as cenas que a mostram ficam sem desenhar e dizem que esperam o retrato, e as outras cenas são desenhadas normalmente; a falha da tarefa lista as cenas que esperam. Um retrato cujo arquivo não pode mais ser lido é deixado de lado do mesmo jeito: a pessoa volta a não ter retrato, e ele é desenhado da próxima vez como qualquer retrato que falta. Depois que um retrato de que a cena precisa falha, o Bardo não compra os outros retratos dessa cena na mesma tarefa. Desenhe o retrato de novo, editando antes a aparência se o provedor recusou, e depois desenhe as cenas, ou tente a tarefa de novo, que faz as duas coisas. Se preferir seguir sem retrato para uma pessoa, **Desenhar sem retrato**, oferecido para todas, faz as cenas dela serem desenhadas só pela descrição: a pessoa mostra **Sem retrato**, nenhum retrato é desenhado, enviado nem cobrado para ela, o rosto dela pode mudar de uma cena para outra, e as cenas que esperavam o retrato dela deixam de esperar. **Usar um retrato** desfaz essa escolha, e as imagens desenhadas sem retrato passam a mostrar **Referência antiga**.

**Salvar em Mundo** e **Salvar na biblioteca global**, embaixo de uma pessoa que volta, a guardam como [personagem](world.md#save) com o retrato, para outros vídeos escolherem. Uma pessoa que é personagem mostra **Do mundo**.

<a id="sheet"></a>
## Folha de três vistas

Um retrato mostra a pessoa só de frente, então um modelo de vídeo que a vira precisa adivinhar o resto. **Desenhar folha**, em **Folha de três vistas** de uma pessoa que tem retrato, a desenha mais uma vez a partir desse retrato: o corpo inteiro de frente, o corpo inteiro de costas e um detalhe do rosto, lado a lado numa só imagem larga. É uma imagem do seu modelo de imagem, cobrada como uma imagem de cena: o botão diz o preço, acima de um orçamento o Bardo pergunta antes, e nenhum outro job desenha uma.

A folha não muda nada nas imagens das cenas, que continuam sendo desenhadas com o retrato. Ela vai com os [clipes](clips.md#references) das cenas desenhadas com esse retrato, no lugar do retrato, e só para os modelos de vídeo cujos provedores documentam imagens de referência; todos os outros modelos recebem o que sempre receberam. Uma pessoa com folha a mostra ali, embaixo dos botões do retrato. **Desenhar folha de novo** faz uma nova no lugar, e **Remover folha** a dispensa sem custo, e os próximos clipes voltam a ir com o retrato.

A folha pertence ao retrato de que foi desenhada: quando o retrato é desenhado de novo ou a aparência é editada, a folha sai junto, e uma nova só é desenhada quando você pede. Uma pessoa desenhada sem retrato não tem folha, nem um objeto que volta, cuja imagem já o mostra sozinho. Uma versão do vídeo em outro idioma começa sem folhas.

<a id="props"></a>
## Objetos que voltam

Quando o mesmo objeto aparece em mais de uma cena (uma xícara, uma lanterna, um caderno), o plano o lista uma vez, no máximo quatro por vídeo, com uma descrição fixa: o que ele é, a forma e o tamanho, os materiais, as cores e as marcas. Antes de desenhar a primeira cena que o mostra, o modelo de imagem desenha a **imagem de referência** dele: o objeto sozinho e inteiro, sobre um fundo liso, no estilo visual do vídeo. Toda cena que o mostra é desenhada com essa imagem e essa descrição, para que a xícara da última cena seja a xícara da primeira. Uma cena é desenhada com no máximo três dessas imagens. A imagem é cobrada como uma imagem de cena, e a estimativa a conta. Um objeto que faz parte de um lugar e nunca sai dele (um balcão, um relógio de parede) entra na descrição do lugar.

Uma cena que mostra um objeto que volta o lista em **Objetos nesta cena**, com a imagem, e tudo o que foi dito acima para as pessoas vale para ele: **Editar descrição** tira a imagem, **Desenhar imagem de novo** faz uma nova, as cenas desenhadas com uma imagem mais antiga mostram **Referência antiga**, uma cena não é desenhada sem a imagem de um objeto que ela mostra, e **Desenhar sem imagem** faz o objeto ser desenhado só pela descrição, então ele pode mudar de uma cena para outra (**Usar uma imagem** desfaz isso). **Salvar em Mundo** e **Salvar na biblioteca global** o guardam como [objeto](world.md#save) do Mundo com a imagem, para outros vídeos escolherem.

Um objeto que você criou no [Mundo](world.md) e escolheu em **Quem aparece** não é listado de novo aqui: ele já vai com a própria imagem. Planos feitos antes dos objetos que voltam não têm nenhum; **Planejar de novo** os encontra.

<a id="same-place"></a>
## O mesmo lugar de cena em cena

Quando mais de uma cena acontece no mesmo lugar (a cozinha, a sala de controle), o plano lista o lugar uma vez com uma única descrição fixa: o que ele é, a época, os objetos principais, a hora do dia, a luz e as cores. Uma cena que acontece ali o mostra em **Lugar**. Uma cena num lugar onde nenhuma outra acontece não tem lugar listado, e descreve o lugar no próprio prompt.

Toda imagem é desenhada com outras imagens do vídeo, que o modelo de imagem recebe como referências ao lado do prompt:

- **Uma cena num lugar já desenhado** recebe a descrição do lugar, a primeira imagem desenhada ali e, quando a cena logo antes dela acontece no mesmo lugar, essa imagem também, para continuar a partir dela: a mesma sala, luz e hora do dia, vistas de outro ângulo.
- **A primeira cena de um lugar** recebe a descrição do lugar e a primeira imagem do vídeo, só para seguir o jeito como ela é desenhada (a técnica, o traço, o nível de detalhe). **Uma cena num lugar só dela** também recebe essa imagem.

A primeira imagem de todas não tem o que seguir, então ela define a cara do vídeo. Uma cena desenhada de novo segue as imagens que o vídeo tem naquele momento, inclusive a primeira cena, então desenhar uma cena de novo mantém a cara das outras. Uma imagem que espera a sua revisão ainda não é referência: aceite-a, e as cenas desenhadas depois passam a segui-la. As referências quase não custam nada a mais: uma imagem custa o mesmo com ou sem elas. Uma imagem grande vai como uma cópia menor (um JPEG do mesmo tamanho), que o Bardo guarda ao lado dela na pasta do projeto.

**Editar lugar** muda a descrição para todas as cenas do lugar; um lugar que você mudou ganha a marca **Editado**. As cenas já desenhadas mantêm a imagem: desenhe-as de novo para usar a nova descrição. As imagens desenhadas com a descrição antiga deixam de amarrar o lugar, então desenhe de novo a primeira cena do lugar, aceite a nova imagem, e as cenas desenhadas depois passam a segui-la. Um lugar não pode ser editado enquanto imagens estão sendo desenhadas. Se você reescrever o prompt de uma cena de modo que ele não cite mais o lugar (o nome em palavras inteiras, com ou sem "the"), a cena sai do lugar e é desenhada sem ele.

Um plano guarda no máximo oito lugares, os que têm mais cenas; uma cena em qualquer outro leva a descrição no próprio prompt. Cenas planejadas antes de existirem lugares não têm nenhum; ainda assim recebem a primeira imagem do vídeo, pelo estilo. **Planejar de novo** dá lugares a elas. Um [modelo](templates.md) de plano de cenas que você mesmo editou também recebe lugares, mas não as regras de storyboard do modelo padrão (uma história em ordem, ficando num lugar por várias cenas).

<a id="style"></a>
## Um estilo para o vídeo inteiro

O [estilo visual](projects.md#style) do vídeo é acrescentado pelo Bardo a cada imagem de cena e a cada retrato, sempre com as mesmas palavras, depois das pessoas e do lugar da cena. Com **Pelas notas do canal**, nada é acrescentado e o visual é o que os prompts das cenas disserem. Um estilo aprendido com o Visual ligado acrescenta a sua linha de renderização em vez disso: o [visual aprendido](styles.md#learned-look) dele funciona do mesmo jeito, e uma linha de renderização alterada conta aqui como outro estilo.

Trocar o estilo, no projeto ou no canal, deixa as imagens como estão. A [linha de avisos](projects.md#attention) passa a dizer quantas são, e **Ver todos** abre **Cenas em outro estilo**:

- **Desenhar todas de novo** desenha todas elas no estilo atual, depois de mostrar quanto custa. O retrato de uma pessoa no estilo antigo é desenhado de novo antes, uma vez, e entra na estimativa; ele toma o lugar do antigo, então voltar ao estilo anterior o desenha mais uma vez, e a pessoa pode sair um pouco diferente das cenas já desenhadas. Cada imagem nova espera a revisão ao lado da atual, como qualquer cena desenhada de novo.
- Uma imagem em outro estilo nunca vai como referência, então não puxa as próximas de volta ao visual antigo. A primeira cena desenhada no estilo novo é desenhada só com o prompt, o lugar e as pessoas dela; as seguintes se guiam pelas imagens novas, mesmo enquanto elas esperam a revisão.
- Desenhar de novo uma cena só faz o mesmo para essa cena. As cenas desenhadas depois seguem a imagem nova dela.

Os prompts das cenas foram escritos para o estilo que o vídeo tinha quando foi planejado. Se eles citam outro visual (um plano feito pelas notas costuma citar), **Planejar de novo** os reescreve para o estilo novo; isso descarta as imagens, então faça antes de desenhar.

<a id="filter"></a>
## Todas ou pendentes

Acima das cenas, **Todas** mostra cada uma e **Pendentes** só as que têm algo por fazer: uma imagem para desenhar ou revisar (na etapa Clipes, um clipe para fazer ou revisar). Cada aba diz quantas cenas tem.

<a id="fit"></a>
## Depois de uma nova narração

Quando a narração é refeita, os tempos das cenas não batem mais e a etapa mostra **Desatualizadas**. Até as cenas baterem de novo com a narração, o Bardo não faz nenhuma imagem ou clipe para elas, porque sairia nos tempos de uma narração que não existe mais: os botões que pagam por isso ficam desligados e dizem por quê, e uma tarefa executada de novo pelo painel Tarefas para sem enviar nada novo. Um clipe que já tinha sido enviado ao provedor ainda é recebido e guardado.

Se a nova narração lê o mesmo texto em que as cenas foram planejadas (o roteiro não mudou), a barra da etapa oferece primeiro **Ajustar à narração**. Isso mantém cada cena com seus prompts, pessoas, lugares, imagens e clipes, e lê de novo, na nova narração, quando cada uma começa e termina. Não custa nada. Uma cena que agora dura mais que o clipe segura o último quadro dele (um clipe feito [em câmera lenta](clips.md#stretch) antes desacelera mais, até onde o limite dele permite), e o corte no [editor](editor.md) recomeça do corte bruto nos novos tempos, como depois de qualquer nova narração.

As duas coisas esperam uma pela outra: enquanto uma narração está sendo feita, as cenas não podem ser planejadas, desenhadas nem animadas, e enquanto cenas, imagens ou clipes estão sendo feitos, uma nova narração espera por eles.

<a id="replan"></a>
## Planejar de novo

Quando o roteiro também mudou, a nova narração lê outro texto e as cenas não podem ser ajustadas a ela: **Planejar de novo** troca as cenas por novas. Se elas já têm imagens ou clipes, o Bardo pergunta antes, porque planejar de novo descarta esses arquivos; ele também pergunta, e diz quantas são, quando há cenas compostas que você fez ou editou à mão. Um prompt que você estava editando e não salvou não vai para nenhuma cena nova: um aviso o guarda, para copiar ou descartar. O mesmo vale para o formulário de uma cena composta com edições que você não salvou; **Copiar** leva os textos dele, um por linha. O que você digitou numa cena livre também fica guardado num aviso. **Planejar de novo** também fica ali sempre que você quiser um novo storyboard para a mesma narração.

<a id="place"></a>
## Posicionar as cenas numa versão

Uma [versão em outro idioma](script.md#versions) começa com as cenas do original, ainda nos tempos do original. Depois que a narração dela fica pronta (gerada ou importada), a etapa mostra **Cenas para posicionar** e a barra oferece primeiro **Posicionar cenas nesta narração**. Cada cena mantém a imagem, o clipe e os prompts e vai para o novo tempo da frase em que começava; o texto dela passa a ser as palavras da nova narração. As frases são encontradas comparando as palavras da adaptação com o que foi narrado, então editar o roteiro antes não atrapalha.

Posicionar também monta o corte da versão a partir do original: o enquadramento, o movimento e a transição de cada cena, as cenas que ele deixou de fora, o estilo e o destaque das legendas, a mixagem e o formato do quadro. Música e SFX vão para o mesmo ponto da narração (a música mantém início e fim nas palavras, um SFX a sua duração). As legendas vêm da nova narração. Cortes e aparas dentro de uma cena, imagens importadas colocadas à mão e textos de legenda editados não vêm junto; refaça-os no [editor](editor.md).

As cenas esticam ou encolhem com as suas frases. **Vale conferir**, na [linha de avisos](projects.md#attention), lista as cenas que agora passam do clipe (o clipe segura o último quadro), as que cresceram mais da metade ou encolheram mais de um terço e as que a versão não narra, que ficam fora do corte. Depois de uma nova narração, posicionar volta a ser oferecido, e até as cenas serem posicionadas nenhuma imagem ou clipe é feito para elas; **Planejar de novo** substitui as cenas como em qualquer projeto.
