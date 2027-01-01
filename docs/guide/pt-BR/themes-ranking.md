---
id: themes-ranking
title: Ideias e ranqueamento
group: strategy
place: themes
tour: themes
---

# Ideias e ranqueamento

[Ideias](bardo:go/themes) transforma um nicho em ideias de vídeo. O modelo de texto escreve as ideias; o motor de decisão (TypeSafe) as ranqueia para o seu canal, com os motivos; você decide quais viram vídeo. Você precisa de uma chave do modelo de texto para receber ideias e de uma chave da TypeSafe para ranqueá-las ([Suas chaves de API](api-keys.md#providers)). [Mostre a tela para mim](bardo:tour/themes).

<a id="pick"></a>
## Canal, nicho e formato

As ideias são escritas para um canal e um nicho. Os nichos disponíveis são os da última pesquisa do canal em [Pesquisa](niche-research.md); antes de qualquer pesquisa, é o próprio nicho do canal. Quando o nicho tem resultados de pesquisa, a oportunidade, a concorrência e a tendência dele aparecem abaixo dos seletores, com a [duração dos vídeos](niche-research.md#format) que elas medem. Uma linha diz como foram os vídeos publicados do canal, quando já têm números. Numa janela estreita os seletores e os botões ficam atrás de **Sugerir ideias…**, acima da lista ([Estilo da interface](settings.md#interface-style)).

**Formato** é para o que as ideias servem, um **Short** ou um vídeo **Longo**. Ele começa no [formato](channels.md#format) do próprio canal; escolher o outro aqui não muda nada no canal. Uma ideia guarda o formato para o qual foi feita, mostrado ao lado da prioridade, e o vídeo dela começa nele. A lista mostra as ideias dos dois.

Os números da pesquisa são os do formato escolhido, ou de vídeos de qualquer duração enquanto só houver um resultado de uma versão anterior. As ideias e os ranqueamentos leem os mesmos números. Um nicho que você não pesquisou para o formato avisa (**Ainda não pesquisado para Short**): **Pesquisar para Short** abre a Pesquisa nessa duração, onde você a roda, e **Sugerir ideias** no resultado traz você de volta.

<a id="suggest"></a>
## Sugerir ideias e ranquear de novo

**Sugerir ideias** pede ao modelo de texto 10 ideias para vídeos do formato escolhido, escritas para o nicho, o público, o estilo e o idioma do canal: as de um Short cabem num momento contado por inteiro, as de um vídeo longo têm o bastante para abrir uma pergunta depois da outra. Cada ideia tem um título, um ângulo e a **primeira frase** do vídeo, as palavras com que o narrador abre. Depois, o motor de decisão ranqueia todas as ideias do nicho que ainda não têm ranqueamento. As duas coisas rodam como tarefa; o custo estimado aparece antes de você começar, e um orçamento definido em [Custos](bardo:go/costs) pergunta antes quando a execução passaria dele.

**Ranquear de novo** aparece quando há ideias esperando: as que você editou, as cujo ranqueamento falhou ou as ranqueadas antes de os seus vídeos terem números. Ele ranqueia só essas, sem pedir ideias novas.

Um ranqueamento é feito com dados do YouTube, então vai embora junto com eles 30 dias depois de feito: a ideia fica, esperando ser ranqueada de novo ([Política de privacidade](privacy.md#kept)).

<a id="learning"></a>
## Ideias que aprendem com os seus resultados

As ideias aprendem com os resultados do próprio canal. Quando um vídeo publicado tem dois dias e os números dele foram sincronizados, o pedido conta ao modelo de texto como foram os seus últimos vídeos, 40 no máximo: o título de cada um, o nicho, as visualizações da primeira semana e onde isso fica em relação ao normal do canal. O modelo de texto procura o que os melhores têm em comum e propõe mais disso, sem copiar nenhum. Uma linha abaixo de **Sugerir ideias** diz quantos vídeos contam. **Sugerir na linha de um estilo** também aprende com eles, dentro do território do estilo. Sem nenhum, nada disso é enviado, e as ideias saem só do canal, do nicho e da pesquisa dele. É a mesma lista que o ranqueamento lê para o [desempenho passado](#reasons).

<a id="in-line"></a>
## Sugerir na linha de um estilo

**Sugerir na linha de um estilo** ([mostrar](bardo:show/themes#themes-in-line)) aparece ao lado de **Sugerir ideias** quando um [estilo aprendido](styles.md) do projeto, ou um global, tem seção **Temas**. Escolha o estilo (o [estilo padrão](channels.md#default-style) do canal vem primeiro quando ele tem um) e clique em **Sugerir**: o modelo de texto propõe 10 ideias novas no território do estilo, os assuntos, os tipos de ângulo e os padrões de título e de gancho, escritas para o canal como qualquer sugestão. Os assuntos dos vídeos de referência do estilo vão junto no pedido como assuntos que nunca devem ser recontados, sem nenhum nome que o estilo deixa de fora de Temas ([Os nomes ficam de fora](styles.md#names)). O nome do próprio estilo não é enviado.

O motor de decisão ranqueia essas ideias como ranqueia qualquer uma, com os mesmos motivos. Cada cartão diz **Na linha de** e o nome do estilo, como ele se chamava então. Aprovar uma inicia um vídeo como qualquer ideia: o estilo não é definido nele, então o vídeo segue o estilo padrão do canal ou o que você escolher para ele ([Estilo deste vídeo](projects.md#learned-style)). Um **Sugerir ideias** simples não envia nada de estilo nenhum, mesmo num canal com estilo padrão.

Quando a seção Temas tem um nome que o estilo deixa de fora (um vídeo de referência mais novo o pôs na lista), nada é pedido até você tirá-lo, ou permiti-lo em Temas, em [Estilos](styles.md#names).

<a id="own-idea"></a>
## Escrever minha ideia

**Escrever minha ideia** ([mostrar](bardo:show/themes#own-idea)) acrescenta uma ideia que você digita, um título com um ângulo e uma primeira frase opcionais, às ideias do nicho, para um vídeo do formato escolhido acima. Quando o projeto tem mais de um canal, pede para qual canal é a ideia; uma ideia para outro canal leva o formato dele. A ideia entra sem ranqueamento: **Ranquear de novo** ranqueia como qualquer outra (uma ideia que você aprova antes não precisa de ranqueamento), e você aprova, edita ou descarta do mesmo jeito ([Aprovar, editar ou descartar](#review)). Para um teste rápido sem canal nenhum, comece um [vídeo avulso](projects.md#loose-videos). Antes de outro canal entrar no lugar de uma ideia não salva, ou outro nicho ou ideia no lugar de uma que você está editando, o Bardo pergunta: **Salvar e abrir**, **Abrir sem salvar** ou **Continuar editando**.

<a id="ranking"></a>
## Prioridade e confiança

As ideias aparecem pela **prioridade**, de 0 a 100, da maior para a menor. Cada card começa pela posição da ideia num selo redondo, depois o título, o ângulo e a primeira frase do vídeo, as etiquetas, os motivos e as ações: o selo fica colorido numa ideia ranqueada, cinza numa que espera ranqueamento, e verde, com o card contornado de verde, numa aprovada. A **confiança** é o quanto o motor de decisão teve certeza da sua resposta menos segura (**Detalhes** tem a de cada uma): uma prioridade alta com confiança baixa merece uma conferida sua.

<a id="reasons"></a>
## Como uma ideia é ranqueada

O motor dá nota a até cinco motivos, cada um de 0 a 100:

- **Prende o espectador**: se a primeira frase da ideia, ouvida nos primeiros segundos, faria um espectador deste canal ficar. Uma ideia sem primeira frase não recebe essa pergunta.
- **Encaixe**: o quanto a ideia combina com o canal, o nicho e o público dele.
- **Tendência**: quanta procura existe pela ideia agora.
- **Concorrência**: o quanto o ângulo está disputado; quanto menos, melhor.
- **Desempenho passado**: como ideias parecidas foram no seu canal, a partir das visualizações da primeira semana dos seus vídeos.

A prioridade pesa o quanto a ideia prende o espectador em 30%, o encaixe em 30%, a tendência em 20% e o espaço que a concorrência deixa em 20%. Sem primeira frase, os outros três pesam nas mesmas proporções, e o card diz que ela falta. O desempenho passado entra quando um vídeo publicado tem dois dias e os números dele foram sincronizados: ele vale 5% por vídeo assim, até 25% a partir de cinco vídeos, e os outros dividem o resto nas mesmas proporções. **Detalhes** mostra os números que o motor leu, a certeza dele em cada motivo e qual modelo ranqueou a ideia, e quando.

As ideias feitas numa versão anterior não têm primeira frase nem formato, e ficam com os motivos que tinham. Elas são ranqueadas com os três pesos acima, viram vídeo no formato do canal, e a abertura delas passa a ser julgada quando você escreve uma em **Editar** e ranqueia de novo.

<a id="review"></a>
## Aprovar, editar ou descartar

- **Aprovar** é o botão principal da primeira ideia que espera. Ele começa um projeto de vídeo a partir da ideia, no canal, e uma linha acima da lista avisa: **Abrir vídeo**, ali, leva você até ele; pelo teclado, o foco já vai para esse botão. A ideia continua na lista, marcada como aprovada, com o seu próprio **Abrir vídeo**. A primeira frase dela vai para o [roteiro](script.md#write) como o jeito de abrir.
- **Aprovar e adiantar…** começa o mesmo vídeo e o abre com o [formulário de adiantar](run-ahead.md#start) por cima, para você escolher até onde o Bardo o leva sozinho. Nada roda até você apertar **Começar** ali. Fechar o formulário mantém o vídeo. Para escolher antes [quem aparece](scenes.md#who-appears) nele, use **Aprovar**, escolha abaixo de **Vídeo iniciado** e depois use **Adiantar…** no vídeo. Depois deste botão, pare na Narração, escolha em Cenas e adiante de novo.
- **Editar** muda o título, o ângulo ou a primeira frase. Uma ideia editada perde o ranqueamento, porque os motivos falavam do texto antigo; use **Ranquear de novo**.
- **Descartar** tira a ideia da lista. A lista conta quantas foram descartadas.

O Bardo não aprova nada no seu lugar: uma ideia só vira vídeo quando você a aprova.

<a id="restart"></a>
## Quando o vídeo dela foi excluído

Uma ideia aprovada cujo vídeo você [excluiu](projects.md#archive) continua aprovada, marcada com **O vídeo dela foi excluído**, e com **Começar um vídeo**: ele começa um novo projeto de vídeo a partir da ideia, como aprovar fez.

<a id="projects"></a>
## Vídeos começados aqui

A lista **Vídeos**, abaixo dos controles, mostra os vídeos começados a partir das ideias do canal, do mais novo para o mais antigo. Clique em um, ou chegue até ele com Tab e aperte Enter, para abri-lo em [Vídeos](bardo:go/videos): escreva o roteiro e depois a narração, as cenas e o resto ([Seu primeiro vídeo](first-video.md#project)).

<a id="next"></a>
## Próximo passo

Depois de publicar, vincule cada publicação na etapa Publicação do projeto. Os números dela aparecem então em [Desempenho](performance-metrics.md) e alimentam as próximas ideias e o desempenho passado no ranqueamento delas.
