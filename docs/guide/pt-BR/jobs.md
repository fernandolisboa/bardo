---
id: jobs
title: Tarefas
group: reference
place: jobs
tour: jobs
---

# Tarefas

Trabalho longo roda como **tarefa**: pesquisa, roteiro, narração, imagens, clipes, render, exportação, envio, sincronização de métricas. As tarefas rodam em segundo plano, então você continua trabalhando enquanto elas andam, e elas sobrevivem ao Bardo fechar. [Mostre o painel](bardo:tour/jobs).

<a id="panel"></a>
## O painel Tarefas

**Tarefas** na navegação abre um painel ao lado da tela em que você está (por cima do lado direito dela, numa janela estreita), e fecha de novo, como o **×** no alto do painel; o número ao lado conta as tarefas rodando ou esperando. A linha de tarefas, à direita da barra de título, diz o mesmo em palavras e também abre o painel; numa janela com menos de 960 px de largura ela fica na dica do ícone **Tarefas**. O painel agrupa as tarefas em **Em execução**, **Na fila**, **Com falha** e **Encerradas**, cada linha com o que a tarefa faz e onde ela está. Uma tarefa que espera a hora dela, como um post agendado, diz quando sai. Uma que terminou diz quando, e quanto custou se pagou um provedor; **custo desconhecido** quando uma chamada não tem preço conhecido. Uma tarefa de um projeto cuja pasta não é encontrada espera, e avisa, até você localizá-la ([Pasta não encontrada](storage.md#not-found)).

Uma tarefa que o Bardo começou sozinho, ao [adiantar](run-ahead.md) um vídeo, tem a marca **Adiantado** ao lado do nome. Cancelar essa tarefa também para o que ele estava adiantando.

<a id="filter"></a>
## Tarefas por projeto

As tarefas rodam para o perfil inteiro, seja qual for o [projeto](your-projects.md) aberto. O filtro **Projeto** no alto do painel mostra as tarefas de um projeto, as que não são de nenhum projeto (um backup, uma atualização, a voz de um narrador, uma resposta do Pergunte ao Bardo) ou todas; ele começa no projeto aberto. Cada linha diz o vídeo e o canal da tarefa, e também o projeto em **Todos os projetos**, com os nomes que tinham quando ela entrou na fila. A contagem ao lado de **Tarefas** na navegação continua sendo do perfil inteiro.

<a id="progress"></a>
## Progresso

Uma tarefa em execução mostra uma barra e o percentual. Uma que falhou no meio fica com a barra onde parou, em vermelho. As telas também mostram as próprias tarefas: uma etapa diz que está gerando, e o resultado aparece quando a tarefa termina, sem precisar olhar o painel.

<a id="cancel"></a>
## Cancelar

**Cancelar** ([mostrar](bardo:show/jobs#job-cancel)) para uma tarefa em execução ou na fila. O que ela já fez fica guardado para uma nova tentativa, e uma chamada que o provedor já respondeu está paga e conta em [Custos](costs.md#spent). Um render ou uma exportação cancelada guarda as redes que já terminou, e uma nova tentativa faz as que faltam.

Um texto que o [provedor de texto](ai-providers.md) ainda está escrevendo (um roteiro, um plano de cenas, um título) é abandonado quando a tarefa é cancelada: o Bardo para de ler e fecha a conexão em vez de esperar o fim. O provedor pode cobrar pelo que escreveu até ali, então [Custos](costs.md#spent) conta uma estimativa do texto inteiro, que pode ser mais do que custou um texto cancelado cedo. Um plano de cenas cuja resposta chega bem na hora em que você cancela não é aplicado ao projeto; ele está pago, e **Tentar de novo** nessa tarefa, ou **Planejar cenas** na etapa Cenas, faz o plano a partir dessa resposta sem pedir de novo ao provedor. Uma versão para outro canal ou um prompt de tomada cuja resposta chega nessa hora também não é aplicado: **Tentar de novo** nessa tarefa usa essa resposta, e pedir a mesma versão ou o mesmo prompt de novo na etapa também. Qualquer outro texto que chega nessa hora (um roteiro, capítulos, um título) é salvo normalmente.

<a id="cancel-clips"></a>
## Clipes já enviados

Quando uma tarefa de clipes (ou de uma ponte) tem clipes num provedor, **Cancelar** pergunta antes: diz quantos foram enviados e o que deles ainda será cobrado. **Cancelar a tarefa** segue em frente, e **Continuar a tarefa** não muda nada.

- **A API da Higgsfield e o BytePlus ModelArk** cancelam um clipe que ainda não começaram. Ele não é cobrado, e o custo dele sai de [Custos](costs.md). **Tentar de novo** envia essa cena como um pedido novo.
- **Um clipe que eles já começaram**, e qualquer clipe enviado ao **Kling, ao Google ou ao plano Higgsfield**, não pode ser cancelado: ele é feito e cobrado, e o custo fica. **Tentar de novo** retoma esse mesmo clipe e não o envia outra vez. **Animar** na cena também, enquanto ela pedir esse mesmo clipe ([Um clipe já pago](clips.md#paid)).
- Quando o provedor não responde ao cancelamento, o Bardo trata o clipe como ainda em andamento, e **Tentar de novo** pergunta como ele ficou.

Fechar o Bardo não cancela nada: os clipes são retomados na próxima vez que ele abrir.

<a id="retry"></a>
## Tentar de novo

Quando um provedor falha por um motivo passageiro (uma conexão que não pôde ser feita, servidor ocupado, limite de requisições), o Bardo tenta de novo sozinho, até quatro tentativas no total, esperando mais a cada vez, e a linha diz qual tentativa falhou. Quando a falha é duradoura, como uma chave que falta ou um login recusado, a tarefa para como **Com falha**, com o que deu errado e **Detalhes**. Com o disco cheio, ela diz isso: o que já estava pronto continua guardado, e **Tentar de novo** continua quando houver espaço. Uma que gastou as tentativas para do mesmo jeito e diz para tentar de novo daqui a pouco: a essa altura nada mais está tentando, e **Tentar de novo** começa outra rodada.

Um pedido pago de texto, imagem, voz ou música que foi enviado e ficou sem resposta não é repetido sozinho: o provedor pode ter feito o trabalho e cobrado por ele. A tarefa para como **Com falha** e diz isso, e [Custos](costs.md#spent) conta uma estimativa do que ele pode ter custado. Veja [Um pedido pago ficou sem resposta](troubleshooting.md#answer-lost).

Um pedido de clipe que o provedor aceitou e que depois terminou sem clipe (falhou, foi cancelado ou esquecido do lado dele) também não é repetido sozinho, porque enviar de novo é um pedido novo. A cena mostra a falha, a tarefa para como **Com falha** quando as outras cenas terminam, e é o **Tentar de novo** que envia a cena outra vez ([Clipes](clips.md)).

**Tentar de novo**, numa tarefa com falha ou cancelada, coloca ela na fila de novo. Ela continua do último ponto que salvou, não do começo, e uma tarefa de imagens ou de clipes faz só as cenas que ainda não entregou: o que você fez depois com uma imagem ou um clipe já entregue (rejeitou, substituiu) não o traz de volta. Um clipe que **Animar**, ou a nova tentativa de outra tarefa, buscou de uma tarefa parada conta como entregue por ela. Quando outra tarefa parada tem um clipe [já pago](clips.md#paid) que é exatamente o que uma cena desta tarefa pede, **Tentar de novo** busca esse clipe em vez de enviar a cena outra vez, sem custo novo; se a cena mudou desde então, ele a envia como sempre. Uma tarefa que você começou com **Pagar de novo por um clipe novo**, ou com **Novo clipe** no chat da cena, não mexe nos clipes pagos de tarefas começadas antes dela e continua fazendo um novo, a não ser que uma tarefa que você começou depois dela tenha o clipe: aí ela busca esse. Uma tarefa de imagens ou de clipes não é tentada de novo enquanto outra trabalha nas mesmas cenas: espere essa terminar (ou, se foi cancelada, parar), para nenhuma cena ser paga duas vezes. O que uma tarefa dessas ainda tem a pagar é conferido como numa tarefa nova: quando as imagens ou os clipes que faltam passariam do [teto](projects.md#mode) do vídeo ou atingiriam o orçamento de um provedor, ou não têm preço, a linha pergunta **Continuar mesmo assim?** antes, contando só o que falta. Resolva antes o que a falha aponta: veja [Solução de problemas](troubleshooting.md).

Uma tarefa parada por um limite do Claude diz qual: o limite do seu plano, um plano sem uso incluído ou uma chave de API sem créditos. Nada foi escrito nem cobrado, e ao lado de **Tentar de novo** a linha oferece a outra [rota do Claude](claude-plan.md#switches) só para aquela tarefa: **Usar a chave de API nesta tarefa** (com o preço quando o Bardo consegue calcular, e a mesma pergunta **Continuar mesmo assim?** quando um orçamento seria atingido) ou **Usar o plano Claude nesta tarefa**. Em um limite do plano, **Tentar de novo depois da renovação** põe a tarefa na fila para quando o limite tiver renovado. Uma tarefa que rodou na outra rota diz isso na linha dela.

Enquanto o Gemini escreve, uma tarefa parada pela [rota do Google](google-plan.md#switches) funciona do mesmo jeito: na cota do seu plano ou num pedido que o plano não aceita ela oferece **Usar a chave do Gemini nesta tarefa**, e quando o crédito da chave do Gemini acabou, **Usar o plano Google AI nesta tarefa**.

Uma tarefa de plano de cenas ou de imagens não volta para a fila enquanto outra tarefa de cenas do mesmo projeto está na fila, em execução ou ainda parando: as duas pagariam pelo mesmo trabalho. E uma tarefa de plano de cenas mais antiga não volta para a fila depois que uma tarefa de cenas mais nova do projeto veio depois dela, porque poderia substituir o plano feito depois: tente de novo a tarefa mais nova, ou planeje de novo pela etapa [Cenas](scenes.md), que pergunta antes.

As outras tarefas em que o provedor de texto escreve um texto (um roteiro, capítulos, uma miniatura, um prompt de música, metadados, ideias, uma versão, a aparência de um narrador, um prompt de tomada, a ficha de um produto) também esperam umas pelas outras: uma delas não volta para a fila enquanto outra tarefa trabalha na mesma coisa, ou enquanto a própria execução cancelada ainda está parando. O teste, o rascunho e a versão final de uma tomada contam como trabalho nessa tomada, junto com o prompt dela. A etapa também não inicia uma nova nesses instantes. Espere terminar e tente de novo.

<a id="restart"></a>
## Fechar o Bardo no meio de uma tarefa

Fechar o Bardo, ou desligar o computador, nunca perde uma tarefa. Na próxima vez que o Bardo abrir, cada tarefa em execução continua do último ponto que salvou, e a tentativa em que estava não conta nas novas tentativas. Uma tarefa que já tinha entregado trabalho a um provedor (um clipe sendo feito, um envio sendo processado) pergunta ao provedor como ficou, em vez de pagar duas vezes. Uma tarefa que esperava a resposta de um pedido pago de texto, imagem, voz ou música, sobre o qual não dá para perguntar, não o envia de novo: ela para como **Com falha**, como num [pedido pago que ficou sem resposta](troubleshooting.md#answer-lost), e [Custos](costs.md#spent) conta uma estimativa do que ele pode ter custado. Uma tarefa esperando nova tentativa, ou esperando a hora dela, continua esperando.

<a id="test"></a>
## Tarefas de teste

Em [Configurações › Sobre](about.md#test-jobs), **Iniciar teste** roda uma contagem de dez segundos que não faz nada e não custa nada, para testar progresso, cancelamento, nova tentativa e o Bardo fechando no meio. **Iniciar teste com falha** falha de propósito, para você ver uma nova tentativa automática e uma falha.
