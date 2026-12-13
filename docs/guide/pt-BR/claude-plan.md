---
id: claude-plan
title: Usar o seu plano Claude
group: getting-started
---

# Usar o seu plano Claude

O Bardo escreve todo o texto com o Claude: ideias de vídeo, roteiros, planos de cena, o chat da cena, pesquisas e as respostas do Pergunte ao Bardo. Por padrão esse texto é pago em dólares pela sua [chave do Claude](api-keys.md#providers). Se você paga um plano Claude (Pro, Max ou Ultra), o uso incluído nele pode pagar esse texto: o Bardo passa a escrever pelo **Claude Code**, o programa de linha de comando da Anthropic, instalado neste computador e com login feito por você. O Bardo nunca faz login por você nem mexe nesse login: ele encontra o programa, confere e o executa como você faria em um terminal.

Por enquanto esta página prepara e confere o Claude Code. Escolher o plano para os textos do Bardo vem numa versão seguinte; até lá, a sua chave continua pagando.

<a id="card"></a>
## O cartão do plano Claude

Em [Configurações › Chaves de API](bardo:go/settings/keys), em **Planos com login**, o campo **Plano Claude** ([mostrar](bardo:show/settings/keys#claude-plan-card)) mostra:

- qual Claude Code o Bardo usa, e se ele o **encontrou** ou **você escolheu**;
- a versão, e se há login no seu plano, com a conta e a data em que o login termina;
- **Conferir**, que lê de novo a versão e o login e faz uma execução mínima (uma resposta de uma palavra no menor esforço), para você saber que o plano responde antes que algo dependa dele;
- **Escolher arquivo…**, e **Usar o encontrado automaticamente** depois que você escolheu um.

Não há botão de login nem de sair: isso é do Claude Code.

<a id="install"></a>
## Instalar o Claude Code

1. Abra o **Terminal do Windows** ou o **PowerShell**.
2. Instale o Claude Code com o comando da página de instalação da Anthropic ([code.claude.com/docs/en/setup](https://code.claude.com/docs/en/setup)). O instalador nativo põe o `claude.exe` em `%USERPROFILE%\.local\bin`.
3. Rode `claude --version`. O Bardo precisa da versão **2.1.318** ou mais nova; numa mais antiga, rode `claude update`.
4. No Bardo, abra [Configurações › Chaves de API](bardo:go/settings/keys): o campo **Plano Claude** diz onde encontrou o Claude Code.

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

Cada execução abre o Claude Code sem janela, a partir de uma pasta vazia do Bardo, e encerra todo processo que ela abriu quando termina ou é parada. O seu pedido entra pela entrada do programa, nunca pela linha de comando. A execução não carrega nada da sua configuração do Claude Code (nem CLAUDE.md, memória, hooks, plugins, skills, comandos ou servidores MCP), não tem ferramentas, não responde a pedidos de permissão e não fica no seu histórico do Claude Code. Antes de enviar qualquer coisa, o Bardo lê qual credencial a execução usaria e a encerra se não for o seu plano que paga: uma execução que seria cobrada de uma chave, um perfil ou um provedor de nuvem não envia nada.

<a id="terms"></a>
## O que as páginas da Anthropic dizem

Conferido quando isto foi escrito; leia as próprias páginas, elas podem mudar.

- O artigo de ajuda da Anthropic *Using Claude Code with your Pro or Max plan* diz que o `claude -p` e os apps que o usam, com login de um plano, consomem os limites de uso do plano. Diz também que uma mudança nisso foi anunciada e depois suspensa.
- A página *Legal and compliance* do Claude Code diz que apps não podem oferecer login do Claude nem lidar com credenciais do Claude, e que isso não impede você de fazer login no Claude Code sem modificações com o seu próprio plano. Diz também que quem desenvolve produtos deve usar chaves de API, e que os limites supõem uso comum e individual.

O Bardo lê isso como permissão para o seu próprio uso, no seu computador, do programa que você instalou e em que fez login. Essa é a leitura do Bardo, não a palavra da Anthropic: a Anthropic pode entender diferente ou mudar as regras. Por isso o caminho só é ligado por você, e a sua chave de API sempre fica.

<a id="api-credits"></a>
## Um atalho: os créditos de API do seu plano

Os planos Max, Ultra e Team incluem créditos mensais de API, gastos com uma chave de API da organização do Claude Console ligada ao seu plano. Crie uma chave lá e salve como a chave do **Claude** do Bardo em [Configurações › Chaves de API](bardo:go/settings/keys): o seu texto passa a ser pago com esses créditos pela chave, sem mais nada para configurar.
