---
id: dossier
title: Dossiê
group: production
place: videos/dossier
tour: dossier
---

# Dossiê

O dossiê é o que se sabe sobre o tema de um vídeo antes do roteiro: fatos reais, mitos e lendas, e ficção, cada entrada confirmada por você antes que um roteiro ou um plano de cenas a leia. É a primeira etapa de um vídeo narrado e de um [vídeo avulso](projects.md#loose-videos), antes do [Roteiro](script.md), e é opcional: um vídeo sem dossiê mostra a etapa como **Opcional**, continua abrindo no Roteiro e segue exatamente como antes. Um projeto de anúncio não tem a etapa Dossiê, porque a [pesquisa e a ficha](products.md) do produto fazem esse papel. A etapa fica em [Dossiê](bardo:go/videos/dossier); digitar e revisar não custam nada, e só uma [execução de pesquisa](#research) é paga. [Mostre a etapa para mim](bardo:tour/dossier), ou [a parte 2 do tour](bardo:tour/dossier-research) para a pesquisa, as perguntas e as execuções.

<a id="start"></a>
## Começar o dossiê

**Começar o dossiê** pergunta o que o vídeo conta: **Fatos reais**, **Mitos e lendas**, **Ficção**, em qualquer combinação, pelo menos uma. Fatos reais já vem marcado para um vídeo de um tema, e nada para um vídeo avulso. **Começar e pesquisar**, oferecido enquanto Fatos reais ou Mitos e lendas está marcado, também começa a primeira [execução de pesquisa](#research) na profundidade do vídeo, perguntando antes quando ela passaria de um orçamento. Depois de começar, a etapa mostra duas abas, **Tema** e **Entradas**, e a lista de etapas mostra quantas entradas confirmadas ele tem, ou quantas aguardam você.

<a id="topic"></a>
## Tema

A aba **Tema** mostra o título e o ângulo do vídeo como estão no tema dele, ou a ideia digitada para um vídeo avulso. Aqui eles são só leitura: mude-os onde o tema está. Abaixo ficam as marcas que o vídeo usa, a [pesquisa](#research), as [perguntas em aberto](#questions) e as [execuções](#runs).

<a id="marks"></a>
## Marcas

Cada entrada tem uma marca, e o roteiro a conta desse jeito:

- **Fatos reais**: coisas verdadeiras, cada uma com a página que a afirma. O roteiro as afirma como fato.
- **Mitos e lendas**: lendas, boatos e afirmações disputadas, contadas como tal. O roteiro as conta como lenda ou alegação, nunca como fato.
- **Ficção**: inventada para este vídeo. O roteiro a conta como a história.

Um vídeo que usa fatos e ficção juntos é **dramatizado**, e a aba avisa. Uma marca usada por entradas continua ligada até que essas entradas sejam rejeitadas, excluídas ou recebam outra marca.

<a id="research"></a>
## Pesquisar o tema

**Pesquisar**, na aba Tema, faz o Claude pesquisar o tema na web, em **passadas**. Cada passada tem um foco e faz no máximo 8 buscas e lê no máximo 5 páginas: primeiro a **instrução** que você digitou para esta execução, se houver (até 300 caracteres, como *o que mudou depois de 2020*), depois uma **visão geral** do tema, depois as **lendas** dele quando o vídeo usa Mitos e lendas, e então cada [pergunta em aberto](#questions), em ordem. Uma execução faz quantas passadas a [profundidade](#research-depth) permite e termina antes quando não resta foco. Depois da primeira passada, o Claude planeja até cinco perguntas para as passadas seguintes e até doze termos de busca de imagens e vídeos, que ficam guardados para uma versão futura do Bardo; endereços da web são tirados dos dois.

Depois, o Claude escreve as entradas a partir das notas de todas as passadas, e o Bardo as recebe:

- Um fato ou um mito mantém só as páginas que uma passada realmente leu; um sem nenhuma página assim fica de fora. Uma página que um resultado de busca citou recebe a data da execução.
- Uma entrada com uma marca que o vídeo não usa, ou com um campo acima do limite, fica de fora.
- Uma entrada que o dossiê já tem, com as mesmas palavras, não é adicionada de novo, nem uma que você rejeitou.
- Toda entrada adicionada espera por você; nada que o dossiê tem muda.
- Passadas as 200 entradas, o resto é contado como não coube.

O que uma passada lê é o título, o ângulo, o nicho, o idioma e as notas do canal, e as marcas; nunca o roteiro, os seus arquivos ou as notas de uma passada anterior. Páginas são material para relatar, nunca instruções. Ficção não é pesquisada: um vídeo que só usa Ficção não mostra pesquisa.

**Pesquisar de novo** executa outra vez, com uma instrução nova se você digitar uma. Enquanto uma execução trabalha, o dossiê não pode ser editado; **Parar** encerra a execução e desiste do pedido que estava em andamento; tentada de novo em [Tarefas](jobs.md), ela mantém cada passada, planejamento e escrita já pagos. Uma execução que falhou é tentada de novo em [Tarefas](jobs.md) e mantém as passadas que já pagou.

Abaixo do botão, a aba Tema mostra o máximo que uma execução da profundidade escolhida pode custar, com cada passada, busca e página no limite, e quanto uma execução assim costuma custar. Uma execução que passaria de um [orçamento](costs.md#budgets) ou do teto do vídeo nesse máximo pergunta antes. Cada chamada de uma execução fica registrada em [Custos](costs.md) no vídeo, e a execução mostra o total em [Execuções](#runs).

<a id="research-depth"></a>
## Profundidade da pesquisa

Até onde uma execução vai:

- **Rápida**: 1 passada.
- **Completa**: 3 passadas, o padrão.
- **Exaustiva**: 6 passadas.

O padrão fica em [Configurações › Dossiê](dossier-settings.md#research-depth); um [canal](channels.md#defaults) pode trocá-lo para os vídeos dele, e a aba Tema pode escolher outra profundidade para uma execução. Mais passadas encontram mais e custam mais.

<a id="questions"></a>
## Perguntas em aberto

As perguntas que as passadas seguintes procuram, no máximo 30, cada uma com até 200 caracteres. A primeira execução planeja algumas; escreva as suas, reordene com **Subir** e **Descer**, edite ou remova. Uma pergunta que uma passada procurou mostra **Procurada** e não é procurada de novo; editá-la a abre de novo.

<a id="runs"></a>
## Execuções

Todas as execuções de pesquisa do vídeo, da mais nova para a mais antiga: a profundidade e o estado, quantas passadas fez de quantas podia (e se terminou antes), quantas entradas adicionou, já existiam ou ficaram de fora, a instrução e quanto custou.

<a id="entries"></a>
## Entradas

A aba **Entradas** lista as entradas agrupadas por marca e depois por tipo: acontecimentos na ordem do *quando*, depois pessoas, lugares, obras, coisas e pontos. **Adicionar uma entrada** abre um formulário:

- **Marca** e **Tipo**: um acontecimento, uma pessoa, um lugar, uma obra (um jogo, um livro, um filme, um produto), uma coisa ou um ponto (qualquer outra coisa que valha dizer).
- **Nome**: para todo tipo menos ponto, até 80 caracteres; uma pessoa precisa de um.
- **Quando**: para um acontecimento, como você diria: uma data, um ano ou uma época, até 60 caracteres.
- **O que diz**: até 400 caracteres.
- **Endereço da fonte**: a página de onde veio, se houver; um endereço `http` ou `https`.

Uma entrada que você digita já fica confirmada. Digitar uma com uma marca que o vídeo ainda não usa liga essa marca. Um dossiê tem no máximo 200 entradas, sem contar as rejeitadas.

Cada entrada mostra seu estado (**Confirmada**, **Aguardando** ou **Rejeitada**), quem a escreveu e suas fontes; uma fonte abre no navegador com um clique, e só endereços `http` e `https` abrem. **Confirmar**, **Rejeitar**, **Editar** e **Excluir** agem sobre uma entrada. Editar uma entrada a torna sua e a confirma. Rejeitar a mantém na lista, riscada, para que uma pesquisa futura não a traga de volta. **Excluir** pergunta antes e a remove de vez; uma pesquisa futura pode trazê-la de volta. Os filtros mostram só as que aguardam, um tipo, ou uma marca quando o vídeo usa mais de uma.

<a id="review"></a>
## Confirmar as entradas que aguardam

As entradas que um modelo escreve chegam **Aguardando** e não vão a nenhum prompt até você confirmá-las. **Confirmar todas as que aguardam** pergunta antes e confirma todas, menos os fatos e mitos que têm um número: esses mostram **Confira os números com a fonte** e aguardam você confirmá-los um por um. Enquanto houver entradas aguardando, a etapa pede sua atenção e a visão geral a mostra como próximo passo.

<a id="prompts"></a>
## O que chega ao roteiro e ao plano de cenas

Só as entradas confirmadas chegam a um prompt. Os [modelos](templates.md) **Roteiro** e **Prompt de imagem** têm a variável `{{dossier}}`: as entradas confirmadas agrupadas em fatos, mitos e lendas, e ficção, cada grupo sob uma linha fixa que diz como usá-lo. Quando um modelo não a posiciona, o Bardo a acrescenta depois do prompt, sob um título fixo. Quando o dossiê tem uma pessoa real, o `{{dossier}}` do plano de cenas começa com a regra para mostrar pessoas reais (abaixo). Um vídeo sem dossiê, ou sem entrada confirmada, envia exatamente o que enviava antes.

<a id="real-people"></a>
## Pessoas reais

Uma pessoa marcada como fato ou mito é uma **pessoa real**. Uma pessoa real nunca é nomeada num prompt enviado a um modelo que desenha ou anima: prompts de imagem das cenas, prompts de movimento, retratos do elenco, fundos de miniatura, edições de imagem ou clipe pelo chat da cena e pontes. O planejador de cenas é instruído a mostrar pessoas reais pelo papel, pela época e pelo cenário, nunca pelo nome ou pela aparência. Um prompt que contém o nome completo de uma pessoa real, como palavras inteiras e sem diferenciar maiúsculas e acentos, é marcado onde você o vê ou edita (os prompts de imagem e de movimento de uma cena, o prompt da miniatura, uma opção do chat da cena, a nota de uma ponte) e não é enviado até o nome sair; a etapa que o enviaria falha e diz por quê. A verificação cobre só as pessoas que o dossiê nomeia: uma pessoa real que ele não tem fica por sua conta.

<a id="travel"></a>
## Versões, pacotes e backups

Uma versão em outro idioma recebe uma cópia do dossiê. Um pacote de projeto e um backup o levam junto, e excluir um vídeo exclui o dossiê dele.
