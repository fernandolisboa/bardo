---
id: claude-plan
title: Usar o seu plano Claude
group: getting-started
---

# Usar o seu plano Claude

Com o Claude como [modelo de texto](ai-providers.md#text), como é até você escolher outro, o Bardo escreve com ele todo o texto: ideias de vídeo, roteiros, planos de cena, o chat da cena, pesquisas e as respostas do Pergunte ao Bardo. Por padrão esse texto é pago em dólares pela sua [chave do Claude](api-keys.md#providers). Se você paga um plano Claude (Pro, Max ou Ultra), o uso incluído nele pode pagar esse texto: o Bardo passa a escrever pelo **Claude Code**, o programa de linha de comando da Anthropic, instalado neste computador e com login feito por você. O Bardo nunca faz login por você nem mexe nesse login: ele encontra o programa, confere e o executa como você faria em um terminal.

Prepare e confira o Claude Code abaixo e depois escolha o plano como a [rota do Claude](#route). Até lá, a sua chave continua pagando.

<a id="card"></a>
## O cartão do plano Claude

Em [Configurações › Chaves e planos](bardo:go/settings/keys), em **Planos com login**, o campo **Plano Claude** ([mostrar](bardo:show/settings/keys#claude-plan-card)) mostra:

- qual Claude Code o Bardo usa, e se ele o **encontrou** ou **você escolheu**;
- a versão, e se há login no seu plano, com a conta e a data em que o login termina;
- **Conferir**, que lê de novo a versão e o login e faz uma execução mínima (uma resposta de uma palavra no menor esforço), para você saber que o plano responde antes que algo dependa dele;
- **Escolher arquivo…**, e **Usar o encontrado automaticamente** depois que você escolheu um.

Não há botão de login nem de sair: isso é do Claude Code.

<a id="route"></a>
## A rota do Claude

Em [Configurações › Quem faz o trabalho](bardo:go/settings/work), **Rota do Claude** ([mostrar](bardo:show/settings/work#claude-route)) diz por onde vão os textos do Claude no Bardo:

- **Chave de API**, o padrão: a API do Claude, paga em dólares pela sua chave do Claude.
- **Plano Claude**: o uso do seu plano, pelo Claude Code do cartão. Pode ser escolhido depois que um **Conferir** passar; até lá o campo avisa.

A escolha fica guardada quando o Bardo reinicia, e a chave continua salva nos dois casos. Com o plano primeiro:

- todo recurso de texto escreve pelo plano, com ou sem chave do Claude salva: ideias, roteiros, planos de cena, o chat da cena, conferências, títulos, traduções e o Pergunte ao Bardo;
- a pesquisa na web (fichas de produto e o dossiê de um vídeo) continua usando a chave de API do Claude, paga em dólares, e ela precisa estar salva; nenhuma [troca](#switches) a leva para o plano. No plano, o Claude Code leria cada página por um segundo modelo, menor, e não daria para segurar a pesquisa nos limites dela, então as fontes com que o dossiê separa fatos de mitos não seriam confiáveis do mesmo jeito. Com o plano primeiro, o cartão avisa isso;
- antes da primeira execução de cada sessão o Bardo confere o Claude Code de novo (também ao abrir). Se a conferência não passar, o trabalho para com o motivo do cartão e nada é enviado; corrija o que o cartão diz e rode o trabalho de novo;
- em [Custos](bardo:go/costs), as execuções no plano não custam nada em dólares; abaixo do total do mês, uma linha diz quantas rodaram e quanto o mesmo texto custaria na API;
- o Bardo só troca de rota sozinho onde você ligou uma [troca](#switches); sem isso, uma tarefa parada pelo limite do plano avisa e oferece a sua chave para aquela tarefa.

No plano, o formato de uma resposta em JSON vai na linha de comando do Claude Code (o programa só o aceita assim), então o Bardo usa o `claude.exe` para elas: com o `claude.cmd` elas falham, pedem o `claude.exe` (**Escolher arquivo…**) e oferecem a sua chave para aquela tarefa. Com a [troca](#switches) do plano ligada, elas vão sozinhas para a sua chave, pagas em dólares.

<a id="switches"></a>
## Quando uma rota não puder pagar

Abaixo da **Rota do Claude**, **Quando uma rota não puder pagar** tem duas trocas, uma para cada direção. As duas ficam desligadas até você ligar, e uma não depende da outra:

- **Quando o limite do plano for atingido, usar a chave de API**: um pedido que o seu plano recusa (o limite de uso, ou uma resposta em JSON pedida pelo `claude.cmd`) vai para a sua chave do Claude, pago em dólares. Antes o Bardo faz a estimativa de preço e a checagem de orçamento de sempre; se o orçamento não cobrir, a tarefa para e diz o motivo.
- **Quando os créditos da API acabarem, usar o plano Claude**: um pedido que a API recusa porque o saldo de créditos da sua chave acabou é escrito no seu plano, sem cobrança em dólares. O plano precisa ter passado em um **Conferir**.

Uma troca só move um pedido que foi **recusado**: sem texto escrito e sem cobrança. Uma resposta que se perdeu no caminho nunca é pedida de novo na outra rota, porque pode ter sido cobrada. A troca vale para aquele pedido e para o resto da tarefa dele; a próxima tarefa começa de novo na primeira rota. Um **limite de requisições** da API (pedidos demais em pouco tempo) nunca troca de rota: ele passa sozinho.

Com a troca desligada, o Bardo não muda de rota naquela direção. A tarefa para, a linha dela no [painel de tarefas](jobs.md#retry) diz o que a parou, e ela oferece:

- em um limite do plano: **Usar a chave de API nesta tarefa**, com o preço quando o Bardo consegue calcular, e **Tentar de novo depois da renovação**, que repete a tarefa no plano depois da renovação;
- quando os créditos da API acabaram: **Usar o plano Claude nesta tarefa**.

Cada botão move só aquela tarefa.

O campo **Plano Claude** mostra o limite do plano como o Claude Code informou por último nesta sessão: quanto foi usado e quando renova, quando o Claude Code diz. Ele vira um aviso quando o plano está perto do limite ou recusou uma execução, e avisa quando os créditos de uso estão ligados na sua conta do Claude (o plano pode então cobrar além do limite; o Bardo não liga nem desliga isso). O Claude Code não diz qual limite é (o da sessão ou o semanal), então o Bardo também não diz. [Custos](bardo:go/costs) mostra a mesma linha abaixo do total do mês, e o painel de tarefas mostra o aviso enquanto o plano estiver perto do limite ou recusando execuções.

<a id="install"></a>
## Instalar o Claude Code

1. Abra o **Terminal do Windows** ou o **PowerShell**.
2. Instale o Claude Code com o comando da página de instalação da Anthropic ([code.claude.com/docs/en/setup](https://code.claude.com/docs/en/setup)). O instalador nativo põe o `claude.exe` em `%USERPROFILE%\.local\bin`.
3. Rode `claude --version`. O Bardo precisa da versão **2.1.354** ou mais nova; numa mais antiga, rode `claude update`.
4. No Bardo, abra [Configurações › Chaves e planos](bardo:go/settings/keys): o campo **Plano Claude** diz onde encontrou o Claude Code.

O Bardo procura no `PATH` (o `claude.exe`, depois o `claude.cmd`) e em `%USERPROFILE%\.local\bin`, e usa o primeiro que encontrar.

<a id="sign-in"></a>
## Fazer login no seu plano

1. No terminal, rode `claude auth login`.
2. Entre com a sua conta Claude no navegador que abrir e autorize o Claude Code.
3. De volta ao Bardo, clique em **Conferir** no campo **Plano Claude**. Ele diz **Com login** e *Conferido* quando uma execução mínima respondeu pelo seu plano.

Se o campo disser que o Claude Code está com login por uma chave de API do Console, um script de chave ou um provedor de nuvem, as execuções seriam cobradas lá, não do seu plano, e o Bardo não vai usá-lo: rode `claude auth logout` e depois `claude auth login` com a sua conta Claude. Quando o campo mostrar a data em que o login termina, faça login de novo com `claude auth login` antes disso.

<a id="choose"></a>
## Escolher qual Claude Code

Qual Claude Code é usado é sempre escolha sua. Com várias instalações, ou uma que o Bardo não encontra (fora do `PATH`), clique em **Escolher arquivo…** e escolha o `claude.exe` (ou `claude.cmd`). O arquivo escolhido vale mais que os encontrados e continua escolhido depois que o Bardo reinicia. Se ele sumir, o campo avisa e o Bardo não troca por outro sozinho: escolha de novo ou clique em **Usar o encontrado automaticamente**.

<a id="isolation"></a>
## O que uma execução do Bardo faz

Cada execução abre o Claude Code sem janela, a partir de uma pasta vazia do Bardo, e encerra todo processo que ela abriu quando termina ou é parada. O seu pedido entra pela entrada do programa, nunca pela linha de comando; só o formato de uma resposta em JSON vai nela. A execução não carrega nada da sua configuração do Claude Code (nem CLAUDE.md, memória, hooks, plugins, skills, comandos ou servidores MCP), não tem ferramentas, não responde a pedidos de permissão e não fica no seu histórico do Claude Code. Antes de enviar qualquer coisa, o Bardo lê qual credencial a execução usaria e a encerra se não for o seu plano que paga: uma execução que seria cobrada de uma chave, um perfil ou um provedor de nuvem não envia nada.

<a id="terms"></a>
## O que as páginas da Anthropic dizem

Conferido quando isto foi escrito; leia as próprias páginas, elas podem mudar.

- O artigo de ajuda da Anthropic *Using Claude Code with your Pro or Max plan* diz que o `claude -p` e os apps que o usam, com login de um plano, consomem os limites de uso do plano. Diz também que uma mudança nisso foi anunciada e depois suspensa.
- A página *Legal and compliance* do Claude Code diz que apps não podem oferecer login do Claude nem lidar com credenciais do Claude, e que isso não impede você de fazer login no Claude Code sem modificações com o seu próprio plano. Diz também que quem desenvolve produtos deve usar chaves de API, e que os limites supõem uso comum e individual.

O Bardo lê isso como permissão para o seu próprio uso, no seu computador, do programa que você instalou e em que fez login. Essa é a leitura do Bardo, não a palavra da Anthropic: a Anthropic pode entender diferente ou mudar as regras. Por isso o caminho só é ligado por você, e a sua chave de API sempre fica.

<a id="api-credits"></a>
## Um atalho: os créditos de API do seu plano

Os planos Max, Ultra e Team incluem créditos mensais de API, gastos com uma chave de API da organização do Claude Console ligada ao seu plano. Crie uma chave lá e salve como a chave do **Claude** do Bardo em [Configurações › Chaves e planos](bardo:go/settings/keys): o seu texto passa a ser pago com esses créditos pela chave, sem mais nada para configurar.
