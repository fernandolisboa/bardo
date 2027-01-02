---
id: costs
title: Custos e orçamentos
group: costs
place: costs
tour: costs
---

# Custos e orçamentos

Cada chamada paga que uma geração faz fica registrada com o que custou: o valor que o provedor informou ou o preço da tabela de tarifas do Bardo. [Custos](bardo:go/costs) mostra um mês disso, por provedor, por canal e por vídeo, e guarda um orçamento mensal para cada provedor. [Mostre a tela](bardo:tour/costs).

<a id="month"></a>
## O mês

Custos abre no mês atual. As setas ao lado do nome voltam um mês por vez e avançam de novo até o atual. Os meses seguem o UTC, como os provedores cobram, então uma chamada feita na última noite do mês no Brasil pode contar no mês seguinte.

<a id="spent"></a>
## Quanto o mês gastou

Os números no topo somam tudo: quanto foi gasto e em quantos provedores, ou que não há gasto registrado; quantos orçamentos, os do app e os das chaves próprias de projetos, estão perto ou além do limite; e quantos modelos rodaram sem preço.

Uma chamada que não entregou nada ainda pode custar dinheiro, e ela é contada. Uma resposta que o provedor cortou ou deixou vazia é contada pelo que o provedor diz ter usado. Um pedido que foi enviado e nunca teve resposta é contado como uma estimativa do que uma chamada dessas costuma custar, porque o provedor pode ter cobrado por ele; veja [Um pedido pago ficou sem resposta](troubleshooting.md#answer-lost).

<a id="style-analysis"></a>
## Análise de estilo

A análise de um [vídeo de referência](styles.md#reference-videos) é paga ao Gemini por tokens, e um vídeo custa cerca de 100 tokens por segundo de trecho. Ela fica registrada no projeto do estilo e sem vídeo; a de um estilo global não tem projeto. O Bardo a confere com o orçamento do Gemini antes de o aprendizado começar, e o preço que ele mostra ali é o máximo em que a chamada chega a ser registrada.

A **escrita de estilo** que vem depois é paga ao provedor do seu modelo de texto por tokens: uma chamada por aprendizado, registrada do mesmo jeito. O preço dela aparece junto com o das análises antes da execução, e a execução confere os dois orçamentos uma vez só.

<a id="ask-bardo"></a>
## Pergunte ao Bardo

Uma pergunta ao [Pergunte ao Bardo](ask-bardo.md) é paga ao provedor do seu modelo de texto com a chave do app, nunca com a de um projeto, e registrada sem projeto e sem canal, então o limite de gasto de um vídeo não a conta. A linha dela mostra o máximo que a pergunta pode custar antes de você perguntar, o orçamento do app para esse provedor é conferido com esse valor, e a resposta mostra o que foi cobrado.

<a id="cost-line"></a>
## O preço em um botão pago

Nas etapas de um vídeo e em Ideias, Mundo, Estilos, Narradores e Produtos, um botão que paga um provedor diz quanto o passo costuma custar, depois do nome (**Gerar roteiro · cerca de US$ 0,21**). O que mais há para saber fica ao lado: o máximo que o passo pode custar quando o Bardo sabe esse máximo (*no máximo US$ 7,41*), a revisão que já está no preço, quem confere. Um passo de que o Bardo só sabe o máximo diz *até* no botão. Quando o preço não cabe no botão, ele fica logo embaixo. Em uma barra acima das cenas ou dos clipes, uma janela estreita tira o nome das ações menores antes de qualquer preço; o que ficava ao lado do botão vai para a dica dele. *Custo estimado* só aparece na revisão antes de um passo grande, como um lote ou um post, como o total do que vai acontecer. O teto do vídeo é conferido quando você clica: um vídeo acima dele avisa no cabeçalho, e um passo que passaria dele pergunta antes.

O orçamento não se repete embaixo de cada botão. Os orçamentos do mês a partir de 80% são ditos aqui, na navegação e, em um vídeo, na [linha de avisos](projects.md#attention), junto do aviso do teto; no editor, embaixo de **Sugerir cortes**. Embaixo de um botão, o orçamento só aparece quando aquele passo seria o primeiro a passar dele, e a linha diz o que acontece ao clicar: o Bardo pergunta antes. Depois que um orçamento é atingido, cada passo pago por ele diz *pergunta antes* ao lado do botão.

Escrever uma [cena livre](scenes.md#custom) conta o que costuma levar e depois o máximo: três conferências dos quadros e duas correções. Aparece aqui como **Cenas livres**, com uma linha para cada provedor quando outro modelo confere. Uma correção que não é necessária não é paga, e filmar é grátis.

Desenhar uma [cena 3D](scenes.md#3d) não custa nada: leva tempo do seu computador, e ela diz quanto antes de desenhar. Só mandar [escrever](scenes.md#3d-written) uma é pago, contado como em uma cena livre, e aparece aqui como **Cenas 3D**. Buscar o terreno de um mapa em relevo também é grátis.

<a id="budgets"></a>
## Orçamentos

**Orçamentos** ([mostrar](bardo:show/costs#costs-budgets)) lista cada provedor pago: quanto a chave do app gastou, o orçamento dele e quanto desse orçamento foi usado. Provedores sem gasto e sem orçamento esperam atrás de uma linha, **7 sem uso**, que abre para listá-los; num mês sem gasto e sem orçamento, todos ficam ali: abra a linha para definir o primeiro. **Definir orçamento** dá ao provedor um limite mensal em dólares (numa janela estreita, é um **+**); **Alterar** e **Remover** mudam esse limite. Cada linha tem o seu campo: um valor digitado espera na linha dele enquanto você abre o de outra, aqui e nas tarifas.

Em todo campo de valor (orçamentos, tarifas e o teto de um vídeo), os centavos vêm depois de uma vírgula ou de um ponto, e os milhares ficam sem separador: 12,50 ou 12.50, 1250. O Bardo recusa um valor que dá para ler de dois jeitos, como 1.000 (mil ou um), em vez de adivinhar.

- **A partir de 80%**: o provedor aparece aqui como **Perto do orçamento**, e o vídeo o cita uma vez ([O preço em um botão pago](#cost-line)).
- **Em 100%**: um passo pago que atingiria o orçamento, ou qualquer um depois que ele foi atingido, avisa ao lado do botão e pergunta **Continuar mesmo assim?** antes de começar. Nada começa além de um orçamento sem a sua confirmação, e nada em andamento é interrompido no meio.

Provedores gratuitos, como a YouTube Data API, têm uma cota diária em vez de preço, então não têm orçamento. O orçamento é mensal; o mês seguinte começa do zero.

A API do X também é um provedor, sem chave: cada post que o Bardo faz no X é cobrado dos créditos do seu app do X e registrado aqui em X (veja [Conectar o X](connect-x.md#costs)). Um orçamento para o X faz um post que chegaria a ele perguntar antes.

<a id="project-keys"></a>
## Chaves próprias dos projetos

Um projeto pode pagar um provedor com a [chave própria](project-keys.md) e ter o próprio orçamento mensal para ela. O que a chave de um projeto paga não está na linha do provedor em **Orçamentos**, que mede só a chave do app; um aviso embaixo da linha diz quanto essas chaves pagaram a mais. **Chaves próprias dos projetos** lista, para cada projeto com chave própria e seja qual for o filtro, quanto ele pagou no mês contra o orçamento do projeto, com os mesmos avisos a partir de 80% e a mesma pergunta em 100%. As duas tabelas somam o que o mês gastou. Cada chamada registra qual chave pagou, então uma chave removida depois ainda mostra o que pagou no mês.

<a id="rates"></a>
## Tarifas e modelos sem preço

**Tarifas** é a tabela de preços que o Bardo usa quando o provedor não informa quanto a chamada custou: por milhão de tokens, por mil caracteres, por segundo de vídeo, por hora de áudio, por mil buscas na web ou por post. Uma [pesquisa de produto](products.md#research) é cobrada em quatro medidores de tokens e mais um: além dos tokens de entrada e de saída, o Claude cobra os tokens que grava no cache e os que lê de volta dele entre as etapas, cada um com a sua tarifa, e cada busca na web. O nome de um modelo vale para todos os modelos que começam com ele. **Editar** muda um preço, **Restaurar** traz de volta o preço do próprio Bardo, e **Adicionar tarifa** dá preço a um modelo que a tabela não tem. Um preço alterado vale para as próximas chamadas; os custos já registrados ficam como estão. Os clipes do [plano Higgsfield](api-keys.md#higgsfield-plan) são pagos em créditos: as tarifas deles estão em dólar a US$ 0,049 por crédito, o preço do plano Plus, então em outro plano edite-as para bater com o seu.

Um passo pago que chamaria um modelo sem preço pergunta antes de começar e diz qual modelo, com o título **Preço desconhecido** ou, quando um orçamento ou o teto do vídeo também é atingido, dentro dessa pergunta: o custo dele não pode ser estimado nem comparado a um orçamento ou ao teto de um vídeo. Quando um modelo rodou sem nenhum preço, as chamadas dele contam como zero, e o número **Chamadas sem preço** diz quais modelos. **Adicionar preço** abre o formulário de tarifa com esse modelo preenchido.

<a id="channels"></a>
## Gasto por canal

**Por canal** mostra quanto os vídeos de cada canal custaram no mês, com uma barra comparada ao canal que mais gastou. Chamadas feitas sem canal, como a amostra de voz ou a aparência de um narrador, contam como **Fora de canais**. **Canal desconhecido** é um que foi excluído e não deixou o nome.

<a id="videos"></a>
## Os vídeos mais caros

**Vídeos mais caros** lista os projetos de vídeo que mais custaram no mês, com o canal de cada um. Um vídeo que você removeu continua aqui como **Vídeo removido**, porque as chamadas dele foram pagas.

<a id="projects"></a>
## Gasto por projeto

**Por projeto** mostra quanto cada [projeto](your-projects.md) gastou no mês, com a cor dele; chamadas feitas para nenhum projeto, como a amostra de voz de um narrador ou uma resposta do Pergunte ao Bardo (sempre paga com a chave do app, seja qual for o projeto aberto), contam como **Fora de projetos**. O filtro **Projeto** embaixo escolhe de quem são os canais e vídeos que **Por canal** e **Vídeos mais caros** mostram. Ele começa no projeto aberto; os números do topo e os orçamentos continuam sendo do perfil inteiro, porque os provedores cobram o perfil. Um custo guarda os nomes do projeto, do canal e do vídeo para que foi, como eram quando foi pago.

<a id="deleted"></a>
## Projetos e vídeos excluídos

Um projeto ou vídeo que você [excluiu](your-projects.md#delete) guarda os custos, com o nome que tinha: **<nome> (excluído em <data>)**. Os projetos excluídos ficam juntos numa linha, **Projetos excluídos**, que abre para listá-los; um vídeo excluído aparece em **Vídeos mais caros**. **Esquecer o nome** passa a mostrá-lo como **Projeto excluído nº <número>** (ou **Vídeo excluído nº <número>**). Os valores nunca mudam, então o total do mês é o mesmo antes e depois de uma exclusão.
