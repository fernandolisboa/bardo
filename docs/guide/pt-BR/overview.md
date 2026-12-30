---
id: overview
title: Visão geral
group: getting-started
place: overview
tour: overview
---

# Visão geral

A **Visão geral** é onde o Bardo abre: o projeto aberto num relance. Ela põe em destaque o vídeo que você abriu por último, com o passo que o faz avançar, lista os outros vídeos em andamento do projeto, as ideias esperando você e, ao lado, os canais do projeto, o gasto dele neste mês e os narradores. [Mostre-me](bardo:tour/overview).

<a id="navigation"></a>
## Como se localizar

A navegação (a barra lateral) tem duas seções:

- **Projeto**: Visão geral, Ideias ([Pesquisa](niche-research.md) e [Ideias](themes-ranking.md) em duas abas), [Vídeos](projects.md), [Narradores](personas.md), [Produtos](products.md), [Modelos de prompt](templates.md), Canais e contas ([Canais](channels.md) e [Contas](network-accounts.md) em duas abas) e [Desempenho](performance-metrics.md).
- **Biblioteca global**: [os personagens, lugares, objetos, estilos, narradores, produtos e modelos que todo projeto pode usar](global-library.md).

Tarefas, Custos, o Guia e as Configurações continuam fixos no pé da barra lateral.

Um número à direita de uma entrada conta o que espera ali: em **Ideias**, as ideias esperando você; em **Vídeos**, os vídeos em andamento. São os mesmos que esta tela lista, e uma entrada sem nada para contar não mostra número. **Tarefas** conta as tarefas na fila ou em execução, e **Custos** mostra o total deste mês; quando um orçamento está quase no fim ou foi atingido, uma marca aparece antes do valor. Enquanto alguma ideia espera, **Ideias** abre nelas em vez de abrir em Pesquisa, em um canal e nicho que tenha uma. Aponte para um número para saber o que ele conta, e para o valor para saber quanto dos orçamentos do mês já foi usado.

A **linha de tarefas**, à direita da barra de título, diz em poucas palavras o que está em andamento ("2 tarefas em andamento"); clique nela para abrir ou fechar o painel [Tarefas](jobs.md).

Numa janela com menos de 960 px de largura a barra lateral vira uma coluna de ícones. Aponte para um ícone para ver o nome, com a contagem, a linha de tarefas ou o total do mês e os orçamentos; a barra de título deixa a linha de tarefas de fora.

<a id="videos"></a>
## Vídeos em andamento

**Retomar** põe em destaque um vídeo do projeto que ainda não foi publicado: o que você abriu por último, ou o mais novo enquanto você não abriu nenhum. Ele traz a miniatura do vídeo, o título, o canal e o formato em texto simples (um anúncio leva uma marca), uma linha com as etapas, a do próximo passo na cor mais forte, e como essa etapa está, como [Vídeos](projects.md) mostra ("Clipes: 7 de 14 clipes").

**Também em andamento** lista os outros vídeos do projeto que ainda não foram publicados, do mais novo ao mais antigo, uma linha para cada: a miniatura, o título, o canal e o formato, as etapas e o próximo passo.

<a id="first-steps"></a>
## Do zero ao primeiro vídeo

Até o Bardo ter o primeiro vídeo, a Visão geral mostra três passos no lugar da lista. Cada um tem seu estado e um botão, e o próximo a fazer tem o botão na cor de destaque:

1. **Crie o primeiro canal** abre [Canais](channels.md) no formulário de um canal novo. Sem nenhum projeto ainda, o canal também cria um. Depois de feito, o passo mostra o nome do canal.
2. **Conecte a IA que vai trabalhar** diz o que ainda falta para o Bardo sugerir ideias: quem escreve (uma [chave](api-keys.md) do Claude, da OpenAI ou do Gemini, ou um [plano](claude-plan.md) seu já testado) e a chave da TypeSafe, que ranqueia. Se o que você conectou ainda não é quem escreve o texto, o botão abre **Quem faz o trabalho**, onde você escolhe. As chaves de voz e imagem podem esperar a vez delas.
3. **Escolha a primeira ideia** abre [Ideias](themes-ranking.md), para pedir ideias ou escrever a sua, o que não precisa de chave. Aprovar uma começa o vídeo dela, e **Abrir vídeo** leva você até ele.

Você pode seguir em qualquer ordem, e um passo feito em outra tela conta aqui. Embaixo ficam o tour de 2 minutos, trazer suas configurações [de outra cópia do Bardo](backup.md#settings-file) e **Pular**, que guarda os passos de vez. Eles também somem sozinhos com o primeiro vídeo, e não aparecem com **Sem projeto** aberto. Se você pulou e ainda não tem vídeo, [traga os passos de volta](bardo:show/overview#overview-first-steps).

<a id="empty"></a>
## Lugares ainda sem nada

Um lugar ainda sem nada diz o que vai ali, por que está vazio e traz, na cor de destaque, o botão que o preenche. Sem vídeo em andamento, e sem os primeiros passos, a Visão geral tem **Abrir Ideias**: um vídeo começa de uma ideia que você aprova em [Ideias](themes-ranking.md). Num projeto sem canal, Visão geral, Pesquisa, Ideias, Vídeos e Desempenho têm **Criar um canal**, que abre [Canais](channels.md) no formulário de um canal novo, pronto para o nome. Sem projeto aberto, eles têm **Abrir um projeto**, que abre o [seletor](your-projects.md); antes de você ter qualquer projeto, eles também têm **Criar um canal**, e o primeiro canal começa um. Uma imagem ainda não feita mostra o ícone de imagem no lugar dela.

<a id="miniatures"></a>
## Miniaturas

A **miniatura** de um vídeo é uma cópia pequena da imagem da primeira cena que tem uma; uma imagem que ainda espera a sua revisão não conta. Numa cena que é só um clipe ([composta](scenes.md#composed), [livre](scenes.md#custom) ou de filmagem encontrada), é um quadro do clipe. Ela nunca é cortada para caber: a imagem de um vídeo vertical fica inteira no meio do espaço. Um vídeo ainda sem imagem mostra um espaço vazio no formato dele, com a cor do projeto num canto; onde o espaço tem o tamanho de uma imagem (um cartão, o vídeo em destaque na Visão geral), o formato leva o tom da cor do projeto e a primeira letra do título. O Bardo faz as cópias pequenas em segundo plano e as guarda separadas do seu trabalho: elas não entram num [backup](backup.md) nem no pacote de um projeto, e o Bardo as refaz quando faltam.

Um vídeo já publicado numa rede fica de fora. Um vídeo cuja publicação espera para sair continua na lista, e diz que espera.

<a id="next-steps"></a>
## O próximo passo

O vídeo em destaque diz o que o faz avançar: confirmar um briefing, escrever ou revisar o roteiro, gravar a narração, planejar as cenas, desenhar ou revisar imagens, animar clipes, abrir o editor para montar o corte, renderizar, exportar e, por fim, enviar o vídeo ou vincular a publicação. O Bardo escolhe a primeira etapa, em ordem, que espera por você. Imagens ou clipes que ainda faltam deixam de contar depois que o vídeo é renderizado: um corte montado com imagens paradas no lugar deles já seguiu em frente.

**Continuar** abre o vídeo em destaque nessa etapa; montar o corte abre o [editor](editor.md). É o único botão da tela na cor de destaque: o Bardo dá essa cor a uma só ação em cada tela, a que faz o trabalho avançar. Quando o passo chama um provedor pago, o custo fica ao lado de **Continuar** ("cerca de US$ 1,40"), pela mesma estimativa que a etapa mostra antes de começar. **Abrir vídeo**, ao lado, mostra o vídeo onde você o deixou.

Um vídeo em **Também em andamento** tem o seu **Continuar**, mais discreto, com o custo ao lado; abrir um vídeo ali faz dele o destaque quando você voltar.

Alguns vídeos não esperam nada que você possa fazer:

- enquanto uma tarefa do vídeo roda, ele diz que o Bardo está trabalhando naquela etapa;
- quando a publicação espera para sair, agendada no Bardo ou na rede, ele diz quando, e **Abrir vídeo** (**Abrir** na lista) mostra o vídeo.

A tela fica então sem botão na cor de destaque: nada ali espera por você.

Enquanto o Bardo [adianta](run-ahead.md) um vídeo, o próximo passo dele diz **Adiantando** e o que o Bardo está fazendo. Quando ele para, o motivo aparece ali. O vídeo em **Retomar** também mostra o que fazer, com **Continuar**; os outros abrem com isso na tela. **Não vistos**, com um número, conta o que ele fez e você ainda não olhou.

<a id="variety"></a>
## Parecido com os últimos vídeos

Quando o vídeo em andamento mais novo de um canal repete a maior parte do que os últimos vídeos do canal fazem, um aviso abaixo do vídeo em destaque diz isso e nomeia o que se repete: o modelo do roteiro, o tamanho, o visual, as primeiras palavras do título e assim por diante. Clique num nome para ir aonde isso muda naquele vídeo. O título e a miniatura mudam na **Publicação**, então até o vídeo ser renderizado eles não têm link. O modelo do roteiro abre [Modelos de prompt](templates.md): uma mudança ali vale para os próximos roteiros, e para este só se você o escrever de novo. É o [aviso de variedade](uploading.md#variety) que as revisões mostram antes de um post, visto enquanto ainda dá tempo de mudar algo, e ele não bloqueia nada. Um canal com poucos vídeos feitos não mostra nenhum.

<a id="ideas"></a>
## Ideias esperando você

A linha **Ideias esperando você** conta as ideias do projeto ainda sem ranqueamento, as ranqueadas esperando aprovação ou descarte e as aprovadas cujo vídeo não existe mais. **Abrir Ideias** vai para [Ideias](themes-ranking.md).

<a id="project"></a>
## O projeto

Ao lado dos vídeos (abaixo deles numa janela mais estreita), a Visão geral mostra quanto o trabalho do projeto gastou neste mês (o mesmo valor que [Custos](costs.md#projects) mostra para o projeto) e o [orçamento](costs.md#budgets) do mês mais perto do limite, com **Abrir Custos** para ver todos, depois os canais do projeto com idioma e país e os narradores padrão dos canais. Quando a pasta do projeto não é encontrada, a Visão geral avisa acima de tudo, com **Localizar…** e **Criar uma pasta nova aqui…** ([Pasta não encontrada](storage.md#not-found)).
