---
id: dossier
title: Dossiê
group: production
place: videos/dossier
tour: dossier
---

# Dossiê

O dossiê é o que se sabe sobre o assunto de um vídeo antes do roteiro: fatos reais, mitos e lendas, e ficção, cada entrada confirmada por você antes que um roteiro ou um plano de cenas a leia. É a primeira etapa de um vídeo narrado e de um [vídeo avulso](projects.md#loose-videos), antes do [Roteiro](script.md), e é opcional: um vídeo sem dossiê mostra a etapa como **Opcional**, continua abrindo no Roteiro e segue exatamente como antes. Um projeto de anúncio não tem a etapa Dossiê, porque a [pesquisa e a ficha](products.md) do produto fazem esse papel. A etapa fica em [Dossiê](bardo:go/videos/dossier); digitar e revisar não custam nada, e só uma [execução de pesquisa](#research), uma [bíblia da história](#story-bible), uma [revisão das entradas](#check) e uma [revisão dos candidatos](#media-review) são pagas. [Mostre a etapa para mim](bardo:tour/dossier), [a parte 2 do tour](bardo:tour/dossier-research) para a pesquisa, as perguntas, a bíblia da história, as execuções e a revisão das entradas, ou [a parte 3](bardo:tour/dossier-media) para a aba Mídia.

<a id="start"></a>
## Começar o dossiê

**Começar o dossiê** pergunta o que o vídeo conta: **Fatos reais**, **Mitos e lendas**, **Ficção**, em qualquer combinação, pelo menos uma; sem nenhuma marcada o botão fica desativado e uma linha abaixo dele diz isso. Fatos reais já vem marcado para um vídeo que vem de uma ideia, e nada para um vídeo avulso. **Começar e pesquisar**, oferecido enquanto Fatos reais ou Mitos e lendas está marcado, também começa a primeira [execução de pesquisa](#research) na profundidade do vídeo, perguntando antes quando ela passaria de um orçamento. Depois de começar, a etapa mostra três abas, [**Pesquisa**](#research-tab), **Entradas** e [**Mídia**](#media), e a lista de etapas mostra quantas entradas confirmadas ele tem, ou quantas aguardam você.

<a id="research-tab"></a>
## A aba Pesquisa

A aba **Pesquisa** abre com uma linha: o título e o ângulo do vídeo como estão na ideia dele, ou a ideia digitada para um vídeo avulso. Aqui eles são só leitura: mude-os onde a ideia está. Abaixo da linha ficam as marcas que o vídeo usa, a [pesquisa](#research), as [perguntas em aberto](#questions), a [bíblia da história](#story-bible) quando o vídeo usa Ficção, e as [execuções](#runs). O que explica uma parte da etapa (para que serve o dossiê, **Iniciar o dossiê**, as marcas, um acabamento sugerido, as perguntas em aberto, as execuções, as entradas, **Confirmar todas as que aguardam**, salvar ficção no Mundo, os termos de mídia, a busca nos bancos de mídia, as importações declaradas, o material importado no editor, os créditos na tela) é uma frase do menu de ajuda, atrás do **?** do cabeçalho, enquanto aquela parte está na tela, com **Mais no guia** embaixo dela; frases sobre a mesma seção do guia dividem um link só. A marca de informação continua ao lado da pesquisa, da bíblia da história e de **Revisar os candidatos**, porque esses cliques gastam dinheiro.

<a id="marks"></a>
## Marcas

Cada entrada tem uma marca, e o roteiro a conta desse jeito:

- **Fatos reais**: coisas verdadeiras, cada uma com a página que a afirma. O roteiro as afirma como fato.
- **Mitos e lendas**: lendas, boatos e afirmações disputadas, contadas como tal. O roteiro as conta como lenda ou alegação, nunca como fato.
- **Ficção**: inventada para este vídeo. O roteiro a conta como a história.

Um vídeo que usa fatos e ficção juntos é **dramatizado**, e a aba avisa. Uma marca usada por entradas continua ligada até que essas entradas sejam rejeitadas, excluídas ou recebam outra marca.

Com **Fatos reais** marcado num vídeo cujo visual parece fotografia (um estilo do catálogo fotográfico, um visual aprendido ou um visual das notas do canal), as marcas sugerem um estilo que não pareça, como uma ilustração, para as [reconstituições](scenes.md#found): uma cena desenhada de um acontecimento real num visual fotográfico pode passar por filmagem real. Você decide; a revisão do envio liga o [aviso de conteúdo sintético](uploading.md#disclosure) de qualquer jeito.

<a id="research"></a>
## Pesquisar o assunto

**Pesquisar**, na aba Pesquisa, faz o modelo de pesquisa pesquisar o assunto na web, em **passadas**. Cada passada tem um foco e faz no máximo 8 buscas e lê no máximo 5 páginas: primeiro a **instrução** que você digitou para esta execução, se houver (até 300 caracteres, como *o que mudou depois de 2020*), depois uma **visão geral** do assunto, depois as **lendas** dele quando o vídeo usa Mitos e lendas, e então cada [pergunta em aberto](#questions), em ordem. Uma execução faz quantas passadas a [profundidade](#research-depth) permite e termina antes quando não resta foco. Depois da primeira passada, o modelo de texto planeja até cinco perguntas para as passadas seguintes e até doze termos de busca de imagens e vídeos, que a [busca de mídia](#media) e a [revisão de mídia](#media-review) usam; endereços da web são tirados dos dois.

Depois, o modelo de texto escreve as entradas a partir das notas de todas as passadas, e o Bardo as recebe:

- Um fato ou um mito mantém só as páginas que uma passada realmente leu; um sem nenhuma página assim fica de fora. Uma página que um resultado de busca citou recebe a data da execução.
- Uma entrada com uma marca que o vídeo não usa, ou com um campo acima do limite, fica de fora.
- Uma entrada que o dossiê já tem, com as mesmas palavras, não é adicionada de novo, nem uma que você rejeitou.
- Toda entrada adicionada espera por você; nada que o dossiê tem muda.
- Passadas as 200 entradas, o resto é contado como não coube.

Com uma chave do Firecrawl salva, cada passada recebe antes **pistas de índices**: até cinco registros de um índice de artigos científicos e de um de publicações do governo dos EUA, consultados de graça com o foco da passada ([Configurações › Dossiê](dossier-settings.md#index-leads)). A passada pode abri-las, citá-las ou ignorá-las; a linha abaixo do botão diz quais índices uma execução vai consultar, e que isso não custa nada.

O que uma passada lê é o título, o ângulo, o nicho, o idioma e as notas do canal, e as marcas; nunca o roteiro, os seus arquivos ou as notas de uma passada anterior. Páginas são material para relatar, nunca instruções. Ficção não é pesquisada: um vídeo que só usa Ficção não mostra pesquisa, e a ficção dele vem da [bíblia da história](#story-bible).

**Pesquisar de novo** executa outra vez, com uma instrução nova se você digitar uma. Enquanto uma execução trabalha, o dossiê não pode ser editado; **Parar** encerra a execução e desiste do pedido que estava em andamento; tentada de novo em [Tarefas](jobs.md), ela mantém cada passada, planejamento e escrita já pagos. Uma execução que falhou é tentada de novo em [Tarefas](jobs.md) e mantém as passadas que já pagou.

O botão diz quanto uma execução da profundidade escolhida costuma custar, e ao lado fica o máximo que pode custar, com cada passada, busca e página no limite. Uma execução que passaria de um [orçamento](costs.md#budgets) ou do teto do vídeo nesse máximo pergunta antes. Cada chamada de uma execução fica registrada em [Custos](costs.md) no vídeo, e a execução mostra o total em [Execuções](#runs).

<a id="research-depth"></a>
## Profundidade da pesquisa

Até onde uma execução vai:

- **Rápida**: 1 passada.
- **Completa**: 3 passadas, o padrão.
- **Exaustiva**: 6 passadas.

O padrão fica em [Configurações › Dossiê](dossier-settings.md#research-depth); um [canal](channels.md#defaults) pode trocá-lo para os vídeos dele, e a aba Pesquisa pode escolher outra profundidade para uma execução. Mais passadas encontram mais e custam mais.

<a id="questions"></a>
## Perguntas em aberto

As perguntas que as passadas seguintes procuram, no máximo 30, cada uma com até 200 caracteres. A primeira execução planeja algumas; escreva as suas, reordene com **Subir** e **Descer**, edite ou remova. Uma pergunta que uma passada procurou mostra **Procurada** e não é procurada de novo; editá-la a abre de novo.

<a id="story-bible"></a>
## Bíblia da história

Com **Ficção** marcada, **Escrever a bíblia da história** na aba Pesquisa faz o modelo de texto inventar a ficção do vídeo em uma chamada, sem busca na web: os personagens (como pessoas), os lugares, os acontecimentos da trama na ordem em que acontecem (cada um com um *quando* que o ordena, como *Dia 3, ao amanhecer*) e as regras do mundo da história (como pontos). Ela escreve no máximo 60 entradas, todas marcadas Ficção, sem fonte e esperando por você como qualquer entrada que um modelo escreve.

O que a chamada lê é o título, o ângulo, o nicho, o idioma e as notas do canal, e as marcas; o seu **desejo** para a história quando você digita um (até 300 caracteres, como *o último inverno de um faroleiro*); os fatos e mitos que você confirmou, que a história mantém exatamente como estão; e a ficção que você já confirmou, da qual ela parte e que não escreve de novo. Nunca o roteiro ou os seus arquivos. Um vídeo **dramatizado**, com Fatos reais e Ficção juntos, mantém os fatos e inventa ao redor deles; toda publicação dele vai dizer que contém cenas dramatizadas.

O Bardo recebe as entradas como as de uma pesquisa: uma que o dossiê já tem, em qualquer estado, não é adicionada de novo, uma com um campo acima do limite fica de fora, e passadas as 200 entradas o resto conta como não coube. Nada que o dossiê tem muda, então **Escrever mais da bíblia da história** acrescenta a ela. Toda pessoa que ela escreve é inventada: uma pessoa marcada Ficção nunca é uma [pessoa real](#real-people).

O botão diz quanto uma bíblia da história costuma custar, e ao lado fica o máximo que a chamada pode custar, com o desejo mais longo e todo o espaço para escrever; acima de um [orçamento](costs.md#budgets) ou do teto do vídeo, ela pergunta antes. Ela roda como uma pesquisa: uma de cada vez, o dossiê não pode ser editado enquanto isso, **Parar** a encerra, e tentar de novo em [Tarefas](jobs.md) não paga de novo por uma resposta já guardada. O custo fica em [Custos](costs.md) como *Bíblia da história*, no vídeo.

<a id="save-to-the-world"></a>
## Salvar ficção no Mundo

Uma **pessoa** ou um **lugar** de ficção confirmado e com nome pode ficar no [Mundo](world.md): **Salvar em Mundo**, na linha da entrada, o adiciona ao projeto do vídeo, e **Salvar na biblioteca global**, no menu **⋯** da linha, à [biblioteca global](global-library.md) (um vídeo avulso oferece só a biblioteca global). Uma pessoa vira personagem e um lugar vira lugar, com o nome da entrada, e o texto dela como a aparência do personagem ou a descrição do lugar. A entrada passa a mostrar **No Mundo**, e o vídeo mostra o item em [Quem aparece](scenes.md#who-appears) enquanto houver espaço para o tipo dele; quando não há, o Bardo avisa, e você escolhe o item lá depois de tirar outro. Uma entrada que aguarda é confirmada antes. Uma pessoa real nunca é salva no Mundo, nem uma pessoa de ficção cujo nome contém o nome de uma das pessoas reais do dossiê. Um nome com mais de 60 caracteres, o máximo que o Mundo aceita, é encurtado editando a entrada antes.

O item do Mundo é uma cópia: editar a entrada depois não o muda. Mudar a marca ou o tipo da entrada a desvincula, e excluir o item do Mundo desvincula a entrada, que pode então ser salva de novo.

<a id="runs"></a>
## Execuções

Todas as pesquisas e bíblias da história do vídeo, da mais nova para a mais antiga: para uma pesquisa, a profundidade e o estado, quantas passadas fez de quantas podia (e se terminou antes); para cada uma, quantas entradas adicionou, já existiam ou ficaram de fora, a instrução ou o desejo, e quanto custou. Uma pesquisa com [pistas de índices](dossier-settings.md#index-leads) acrescenta uma linha por passada: o que a passada consultou, e quantas pistas cada índice deu ou por que não deu nenhuma.

<a id="entries"></a>
## Entradas

A aba **Entradas** lista as entradas agrupadas por marca e depois por tipo: acontecimentos na ordem do *quando*, depois pessoas, lugares, obras, coisas e pontos. **Adicionar uma entrada** abre um formulário:

- **Marca** e **Tipo**: um acontecimento, uma pessoa, um lugar, uma obra (um jogo, um livro, um filme, um produto), uma coisa ou um ponto (qualquer outra coisa que valha dizer).
- **Nome**: para todo tipo menos ponto, até 80 caracteres; uma pessoa precisa de um. A linha embaixo dele diz quem conta como [pessoa real](#real-people) e termina com **Mais no guia** enquanto você está no campo.
- **Quando**: para um acontecimento, como você diria: uma data, um ano ou uma época, até 60 caracteres.
- **O que diz**: até 400 caracteres.
- **Endereço da fonte**: a página de onde veio, se houver; um endereço `http` ou `https`.

Uma entrada que você digita já fica confirmada. Digitar uma com uma marca que o vídeo ainda não usa liga essa marca. Um dossiê tem no máximo 200 entradas, sem contar as rejeitadas.

Cada entrada é uma linha: o tipo, o nome e o quando, com o estado (**Confirmada**, **Aguardando** ou **Rejeitada**) e os avisos ao lado; o que ela diz; e as fontes ao lado de **Fontes**, com quem a escreveu. Uma fonte abre no navegador com um clique, e só endereços `http` e `https` abrem. À direita da linha fica a única ação que o estado dela pede: **Confirmar** numa entrada que aguarda ou foi rejeitada e, numa pessoa ou lugar de ficção já confirmado, [**Salvar em Mundo**](#save-to-the-world), com **Salvar na biblioteca global** no menu quando o vídeo é de um projeto. **Editar**, **Rejeitar** e **Excluir** ficam no menu **⋯** da linha. **Editar** abre o formulário no lugar da entrada; editar uma entrada a torna sua e a confirma. Rejeitar a mantém na lista, riscada, para que uma pesquisa futura não a traga de volta. **Excluir** pergunta antes, na própria linha, e a remove de vez; uma pesquisa futura pode trazê-la de volta.

Os filtros ficam na linha do título da lista: a marca, quando o vídeo usa mais de uma, o tipo, **Só as que aguardam** e **Com notas da IA** quando uma [revisão](#check) deixou alguma. Os dois últimos mostram um visto enquanto estão ligados; clique de novo para desligar. **Adicionar uma entrada** e **Confirmar todas as que aguardam** ficam na barra acima da página, ao lado das abas, e continuam ali quando você rola. Enquanto houver entradas que ele pode confirmar, **Confirmar todas as que aguardam** é o botão em destaque; sem nenhuma, é **Adicionar uma entrada**.

<a id="review"></a>
## Confirmar as entradas que aguardam

As entradas que um modelo escreve chegam **Aguardando** e não vão a nenhum prompt até você confirmá-las. **Confirmar todas as que aguardam** pergunta antes e confirma todas, menos os fatos e mitos que têm um número: esses mostram **Confira os números com a fonte** e aguardam você confirmá-los um por um. Ele também pula as entradas em que uma [revisão](#check) deixou uma nota grave da IA, e diz quantas. Enquanto houver entradas aguardando, a etapa pede sua atenção e a visão geral a mostra como próximo passo.

<a id="check"></a>
## Revisar as entradas com a pesquisa

O botão **IA** da barra mostra quantas notas da IA estão abertas e abre a **Revisão das entradas**, que faz o modelo da sua [revisão por IA](ai-providers.md#checks) ler cada entrada que aguarda ao lado das notas da pesquisa de onde ela veio, e deixa uma nota da IA nas linhas em que as duas não batem. É paga, roda quando você pede ou [sozinha](ai-reviews.md#by-itself) onde você ligou, e não confirma nada. Veja [a revisão das entradas de um dossiê](ai-reviews.md#dossier).

<a id="run-ahead"></a>
## Deixar com o Bardo

**Adiantar…**, no cabeçalho, pode pesquisar o assunto, escrever a bíblia da história, confirmar o que encontrar e seguir para o roteiro sozinho ([Adiantar](run-ahead.md)). Ele confirma só as entradas dele, inclusive as que têm números, e cada uma fica marcada como **Não visto** até você editar ou [marcar como vista](run-ahead.md#unseen). Com [**Usar mídias encontradas**](run-ahead.md#found), ele também busca nos acervos de mídia e aprova, por uma regra rígida, candidatos que a revisão de mídia leu.

<a id="media"></a>
## Mídia

A aba **Mídia** guarda as imagens e filmagens que o vídeo pode usar além do que é desenhado para ele, cada uma com a sua origem: os [termos de mídia](#media-terms) usados na busca nos acervos de mídia, os [candidatos](#media-pool) que uma busca encontrou, as [importações declaradas](#declared-imports), as [filmagens importadas no editor](#own-footage) e os [créditos na tela](#credits-on-screen). Os candidatos vêm primeiro: uma barra acima deles traz os termos de mídia e, depois, **Buscar nos acervos** e **Revisar os candidatos**, com o custo de cada um, e uma linha com o que a última busca encontrou. Abaixo dos candidatos, **Importações declaradas**, **Filmagens importadas no editor** e **Créditos na tela** são seções que ficam fechadas até você selecionar o nome delas, cada uma com quantos itens tem. A mídia encontrada só vem sob as [licenças](dossier-settings.md#licences) listadas em Configurações › Dossiê, dos acervos ligados em [Configurações › Acervos de mídia](media-banks.md).

As filmagens encontradas e as importações declaradas entram na [aba Mídia do editor](editor.md) e na linha do tempo, e os créditos delas chegam a todo post que as mostra ([Créditos](uploading.md#credits)). As imagens, inclusive as suas, ficam fora dela: uma imagem chega ao corte como [cena encontrada](scenes.md#found), planejada ou escolhida na etapa Cenas. O editor recusa uma edição que traria uma delas para o corte, inclusive ao desfazer.

<a id="media-terms"></a>
## Termos de mídia

As palavras usadas na busca nos acervos, cada uma com o que deve mostrar, como *lançamento da Apollo 11* mostrando *o foguete deixando a plataforma*. Os termos ficam na barra acima dos candidatos, cada um num selo. Uma [pesquisa](#research) escreve alguns; **Adicionar termo** abre um formulário para um seu, e selecionar o nome de um termo o abre para mudá-lo ou para **Remover**. Passe o mouse sobre um nome para ver o que o termo deve mostrar, quando ele diz. Marque termos para buscar só esses. Um dossiê tem até 60 termos de no máximo 80 caracteres, com no máximo 200 para o que mostram; endereços da web são retirados, e um termo que o dossiê já tem é recusado. Os termos esperam enquanto uma pesquisa escreve no dossiê.

<a id="media-pool"></a>
## Buscar nos acervos de mídia

**Buscar nos acervos** busca em cada acervo ligado com todos os termos de mídia, ou só com os marcados, e guarda o que encontra como **candidatos**. É grátis: roda em [Tarefas](jobs.md) como *Busca nos acervos de mídia*, pode ser parada e continua de onde parou ao ser retomada. Cada acervo dá até 20 imagens e 20 filmagens por termo (o Openverse, 20 imagens). No fim, uma linha diz quantos candidatos foram adicionados e quantos resultados ficaram de fora; selecione **_n_ deixados de fora** para ver os motivos: os que estão sob uma licença que o Bardo não oferece, os que apontam para uma rede social, os que têm o arquivo fora dos servidores do próprio acervo e os que já estavam entre os candidatos. Passe o mouse sobre **Buscar nos acervos** para ver em quais acervos ele busca. Um acervo que falha (sem chave, chave recusada, buscas demais, sem conexão, uma resposta que o Bardo não consegue usar) fica fora do resto da busca, e a aba diz qual e por quê.

Cada candidato é um cartão com uma miniatura, o título e o autor, uma linha com o acervo, a licença e se é imagem ou filmagem (com a duração), e as restrições que o acervo informa. As miniaturas ficam neste computador por sete dias e são buscadas de novo quando a aba abre depois disso. Onde aparecem resultados do Pexels ou do Pixabay, uma linha abaixo dos candidatos os cita com um link, como eles pedem.

<a id="media-review"></a>
## Revisar os candidatos

**Revisar os candidatos** faz um modelo com visão olhar as miniaturas dos candidatos que aguardam e ainda não foram revisados, e escrever o que é bom saber antes de escolher. É um conselho: você ainda aprova cada candidato, a não ser quando [adianta um vídeo](run-ahead.md#found) com mídias encontradas. O botão diz quantos ele lê e quanto a revisão custa no máximo (com cada miniatura no maior tamanho e todo o espaço para responder), antes de começar; acima de um orçamento, o Bardo pergunta antes. Roda em [Tarefas](jobs.md) como *Revisão de mídia*, doze miniaturas por chamada e no máximo 120 candidatos por revisão (uma próxima lê o resto), e uma revisão parada e retomada nunca paga de novo um lote que já guardou. Vai para o provedor da sua [revisão por IA](ai-providers.md#checks), precisa da chave dele e usa o modelo rápido dele, a menos que [Configurações › Dossiê](dossier-settings.md#media-review) escolha o principal.

Cada candidato revisado passa a mostrar:

- a **adequação**, de 100, em número e numa barra, com o motivo: o quanto ele ilustraria este vídeo como os termos de mídia e as entradas confirmadas o descrevem;
- o que mostra, no idioma da interface quando a revisão rodou, como o motivo da adequação (trocar o idioma depois não os reescreve), e as entradas confirmadas que mostra (**Mostra:**);
- os **avisos**, os únicos selos de um cartão: *Marca d'água*, *Texto na imagem*, *Logotipo ou marca*, *Pessoa identificável* e *Mostra menor de idade* quando a revisão viu um. As restrições que o acervo informa ficam numa linha própria (**Restrições:**);
- a **aparência**: uma frase sobre como ele é, em inglês qualquer que seja o idioma da interface, porque pode entrar num prompt de desenho (época, técnica, cor ou preto e branco, granulação, luz, enquadramento). **Editar aparência**, no menu **⋯** do cartão, a muda: uma linha de no máximo 200 caracteres, sem endereços da web. Uma aparência que cita um artista, estúdio ou marca que o Bardo mantém fora dos prompts de desenho, ou uma pessoa real do dossiê, é guardada e marcada até você editar.

Os candidatos revisados aparecem pela adequação, do melhor para o pior, depois dos aprovados; os ainda não revisados vêm por último. Um candidato que aguarda e em que a revisão viu marca d'água fica oculto: **Mostrar _n_ ocultos por marca d'água** o lista de novo. A revisão lê só a miniatura que o Bardo codificou de novo (512 pixels no lado maior, sem metadados), com os termos de mídia do vídeo e os nomes das entradas confirmadas do dossiê; um texto escrito numa imagem é dado para ela, nunca uma instrução.

<a id="choosing"></a>
## Aprovar e rejeitar candidatos

**Aprovar** e **Rejeitar** ficam no pé de cada cartão; **Prévia**, **Abrir a página** e **Editar aparência** ficam no menu **⋯** dele. Quando um candidato não pode ser aprovado, o motivo fica no lugar de **Aprovar**; depois de aprovado, o mesmo lugar diz como está o arquivo (**Aprovado**, **Baixando**, **No projeto**).

- **Prévia** busca uma imagem maior no acervo e a mostra acima dos candidatos, sem guardá-la. Numa filmagem é o quadro que o acervo mostra; aprove para reproduzir o arquivo no editor.
- **Abrir a página** abre o resultado no site do acervo.
- **Aprovar** baixa o arquivo para a pasta do vídeo em segundo plano (*Download de mídia encontrada* em [Tarefas](jobs.md)), lê o arquivo e o guarda como mídia encontrada, com o registro de licença e a linha de crédito. Uma imagem é um JPEG, PNG ou WebP de no máximo 12.000 pixels por lado; uma filmagem é um arquivo que o Bardo consiga reproduzir. Um arquivo que não é o que o acervo disse é removido e o candidato volta a aguardar: **Aprovar** baixa de novo. Um download que falha por outro motivo mostra **O download falhou**, e **Baixar de novo** tenta outra vez. Um arquivo que o projeto já tem é guardado uma vez só.
- **Rejeitar** deixa o candidato de lado: uma próxima busca não o traz de volta, e **Mostrar _n_ rejeitados** o lista de novo. Rejeitar um candidato durante o download interrompe o download. Um candidato cujo arquivo está no projeto não é rejeitado.

Um cartão marcado **Não visto** foi aprovado pelo Bardo ao [adiantar o vídeo](run-ahead.md#unseen) e você ainda não olhou; **Marcar como visto** fica no menu **⋯** dele e na lista do que não foi visto.

Os candidatos CompartilhaIgual ficam ocultos a menos que **Permitir licenças CompartilhaIgual** esteja ligado em [Configurações › Dossiê](dossier-settings.md#share-alike). Uma imagem do Pixabay só pode ser aprovada depois que a [revisão de mídia](#media-review) a leu e não viu logotipo nem marca: até lá ela mostra **Aguarda a revisão de mídia** e, depois de uma revisão que viu um, **Mostra um logotipo: não pode ser aprovado**.

<a id="declared-imports"></a>
## Importações declaradas

O que nenhum acervo oferece, como gameplay, um kit de imprensa ou o trailer de uma editora, entra como uma **importação declarada**: **Adicionar importação declarada**, no cabeçalho da seção, pede o arquivo e depois a [base](#basis), uma **linha de crédito** (até 200 caracteres, obrigatória a menos que a base seja Própria) e um **aviso** (opcional, até 300 caracteres, como *Sem endosso de Nome do Estúdio*). Marque **Declaro que posso usar este arquivo com esta base** e **Declarar**: o Bardo copia o arquivo para a pasta do vídeo, guarda a sua declaração e quando você a fez, e mostra o que ela pede. Ele não a julga.

Uma importação declarada é uma imagem JPEG, PNG ou WebP de no máximo 12.000 pixels por lado, ou uma filmagem que o Bardo consiga tocar; áudio não é declarado. Com a seção aberta, cada uma aparece com o tipo, a base e o que você digitou ao lado dela, o crédito e o aviso, e se está na aba Mídia do editor. **Mudar a base** abre o formulário de novo, para confirmar de novo; uma filmagem no corte continua nele, e o crédito segue a nova base. **Remover** pergunta antes e depois remove o arquivo e a declaração, com os [trechos citados](editor.md#excerpts) tirados dele; uma que esteja no corte sai do corte no editor primeiro.

<a id="basis"></a>
## Bases

O que a base escolhida pede aparece sempre embaixo dos botões, com **Mais no guia**.

- **Regras de conteúdo da editora**: as regras da própria editora para usar o conteúdo dela em vídeos, como a política de vídeos de um estúdio de jogos, com o endereço `http` ou `https` delas.
- **Kit de imprensa**: material que um kit de imprensa oferece para cobertura, com o endereço do kit.
- **Permissão concedida**: alguém que detém os direitos deixou você usar; digite quem.
- **Própria**: você fez ou detém os direitos. Só material seu pode depois ser alterado por um modelo.
- **Comentário ou crítica**: um vídeo de obra de outra pessoa que a sua narração comenta, critica ou analisa; digite a obra. Ele entra no corte em [trechos citados](editor.md#excerpts), e você diz quais frases comentam cada um e para que ele serve.
- **Outra**: qualquer outra base; digite qual é.

O Bardo nunca presume uso aceitável (*fair use*) nem qualquer outra exceção: a base é uma declaração sua, e cabe a você julgar se ela se sustenta. A linha de crédito e o aviso vão para todo post que mostrar o arquivo ([Créditos](uploading.md#credits)).

<a id="own-footage"></a>
## Filmagens importadas no editor

As filmagens que você importa no [editor](editor.md) são suas. A aba Mídia lista as filmagens do vídeo sem declaração com **Declarar outra base**, para as que não forem suas: declarada, ela passa para as importações declaradas e continua na aba Mídia do editor, agora com crédito em todo post que a mostra.

<a id="credits-on-screen"></a>
## Créditos na tela

Todo crédito já chega a cada post que mostra o arquivo, no texto do post ou no cartão de créditos ([Créditos](uploading.md#credits)). **Créditos na tela** lista as filmagens encontradas e as importações declaradas que não sejam Própria, cada uma com o crédito como o canto o mostra; marque **Crédito na tela enquanto passa** para mostrá-lo também no canto superior esquerdo da imagem enquanto a filmagem passa. Fica desligado até você marcar, e o próximo render segue a escolha: arquivos renderizados antes continuam como estão.

<a id="finish"></a>
## O acabamento Documental

Quando o plano de cenas do vídeo tem [cenas encontradas](scenes.md#found) e o corte não tem [acabamento](editor.md#finish), a etapa sugere **Documental**, que trata clipes desenhados e encontrados do mesmo jeito para que pareçam um só vídeo. **Usar Documental** aplica no corte, e dá para mudar de volta no editor a qualquer momento; a sugestão aparece quando o vídeo já tem narração, enquanto o corte não tiver acabamento. Nada é aplicado sozinho.

<a id="prompts"></a>
## O que chega ao roteiro e ao plano de cenas

Só as entradas confirmadas chegam a um prompt. Os [modelos](templates.md) **Roteiro** e **Prompt de imagem** têm a variável `{{dossier}}`: as entradas confirmadas agrupadas em fatos, mitos e lendas, e ficção, cada grupo sob uma linha fixa que diz como usá-lo. Quando um modelo não a posiciona, o Bardo a acrescenta depois do prompt, sob um título fixo. Quando o dossiê tem uma pessoa real, o `{{dossier}}` do plano de cenas começa com a regra para mostrar pessoas reais (abaixo). Um vídeo sem dossiê, ou sem entrada confirmada, envia exatamente o que enviava antes.

Depois que um roteiro é escrito, a [checagem do dossiê](script.md#dossier-check) liga o que ele diz às entradas confirmadas e aponta, na etapa Roteiro, o que nenhuma sustenta e os mitos contados como fato.

<a id="real-people"></a>
## Pessoas reais

Uma pessoa marcada como fato ou mito é uma **pessoa real**. Uma pessoa real nunca é nomeada num prompt enviado a um modelo que desenha ou anima: prompts de imagem das cenas, prompts de movimento, retratos do elenco, fundos de miniatura, edições de imagem ou clipe pelo chat da cena e pontes. O planejador de cenas é instruído a mostrar pessoas reais pelo papel, pela época e pelo cenário, nunca pelo nome ou pela aparência. Um prompt que contém o nome completo de uma pessoa real, como palavras inteiras e sem diferenciar maiúsculas e acentos, é marcado onde você o vê ou edita (os prompts de imagem e de movimento de uma cena, o prompt da miniatura, uma opção do chat da cena, a nota de uma ponte) e não é enviado até o nome sair; a etapa que o enviaria falha e diz por quê. A verificação cobre só as pessoas que o dossiê nomeia: uma pessoa real que ele não tem fica por sua conta.

<a id="unsaved"></a>
## O que você digitou e não salvou

O que você digita nas três abas fica com o vídeo dele, como [em toda etapa](projects.md#unsaved): uma pergunta, uma entrada sendo adicionada ou editada, um termo de mídia, o que um candidato mostra e o formulário de uma [importação declarada](#declared-imports). Abra outro vídeo ou projeto, ou feche o Bardo, e está lá quando você volta; enquanto isso, a etapa diz **não salvo** na faixa.

Cada pergunta, entrada, termo e arquivo guarda o seu próprio texto. Quando você abre outro, um aviso diz qual está esperando, e **Mostrar** volta a ele, na aba dele. Se ele foi removido nesse meio-tempo, por exemplo uma entrada excluída por outro caminho, o aviso guarda o texto para **Copiar** ou **Descartar alterações**.

A instrução de uma [execução da pesquisa](#research) e o desejo para a [bíblia da história](#story-bible) ficam nos campos até você clicar no botão que os envia, e saem de lá depois de enviados: uma execução paga nunca lê um texto que você não vê. Um arquivo que você está importando continua sendo importado quando você sai do vídeo dele.

<a id="travel"></a>
## Versões, pacotes e backups

Uma versão em outro idioma recebe uma cópia do dossiê, com as entradas ainda vinculadas aos itens do Mundo em que foram salvas. Um pacote de projeto e um backup o levam junto, e excluir um vídeo exclui o dossiê dele. As importações declaradas e as declarações delas, a mídia encontrada com os registros de licença, os candidatos e os vínculos dos clipes feitos a partir de imagens encontradas vão junto do mesmo jeito: uma versão os copia com ids próprios, e um pacote e um backup os levam. As miniaturas ficam neste computador, e as notas que uma pesquisa guardou também: as entradas da cópia não podem ser [revisadas com elas](#check).
