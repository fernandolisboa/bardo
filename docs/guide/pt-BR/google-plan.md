---
id: google-plan
title: Usar o seu plano Google AI
group: getting-started
---

# Usar o seu plano Google AI

Se você paga um plano Google AI (Pro ou Ultra), o uso incluído nele pode pagar os textos do Google no lugar da sua [chave do Gemini](api-keys.md#providers). O Bardo chega ao plano só pela **linha de comando do Antigravity** (`agy`), o programa do próprio Google, instalado e com login feito por você neste computador. O Bardo nunca faz login por você, nunca lê o login do programa e nunca muda as configurações dele: ele encontra o programa, verifica-o e o roda como você poderia rodar num terminal.

Isto é opcional e vem com um risco que você deve ler antes: veja [O que os termos do Google dizem](#terms). Prepare e confira o plano abaixo, depois escolha-o como a [rota do Google](#route). Até lá, a sua chave do Gemini continua pagando os textos do Google.

<a id="card"></a>
## O cartão do plano Google AI

Em [Configurações › Chaves e planos](bardo:go/settings/keys), em **Planos com login**, o campo **Plano Google AI** ([mostrar](bardo:show/settings/keys#google-plan-card)) mostra:

- qual linha de comando do Antigravity o Bardo usa, e se ele a **encontrou** ou se **você a escolheu**;
- a versão, os modelos Gemini que o seu plano lista e a cota do plano: quanto resta de cada parte e quando ela se renova, até onde o programa informa;
- se os créditos de IA estão ligados nas configurações do Antigravity (as execuções do Bardo os desligam para si mesmas);
- o que os termos do Google dizem, com a caixa para marcar;
- **Conferir**, que lê tudo isso de novo e, com a caixa marcada, faz uma execução mínima (uma resposta de uma palavra, no esforço mais leve de um modelo Gemini) com todas as ferramentas negadas, para você saber que o plano responde antes que algo dependa dele. O programa envia as próprias instruções longas em toda execução, então até essa execução usa um pouco do plano;
- **Escolher arquivo…**, que confere na hora o arquivo que você escolhe (com a caixa marcada, essa conferência também faz a execução mínima), e, depois que você escolheu um, **Usar o encontrado automaticamente**.

Não há botão de login nem de sair: eles são da linha de comando do Antigravity.

O cartão diz por que o plano não pode ser usado quando:

- a versão é mais antiga que a **1.5.22**: rode `agy update`;
- o programa está sem login: veja [Entrar no seu plano](#sign-in);
- as configurações do Antigravity mandam os pedidos para uma chave do Gemini (`modelProvider`) ou o login foi feito com um projeto do Google Cloud (`gcp`): as execuções seriam cobradas lá, não no seu plano;
- o seu plano não lista nenhum dos modelos Gemini com que o Bardo escreve;
- uma execução não mostrou todas as ferramentas negadas: o Bardo a para e não usa o plano.

<a id="route"></a>
## A rota do Google

Em [Configurações › Quem faz o trabalho](bardo:go/settings/work), **Rota do Google** ([mostrar](bardo:show/settings/work#google-route)) diz por onde vão os textos do Bardo enquanto o Google os escreve (veja [Quem escreve os textos](ai-providers.md#text)):

- **Chave do Gemini**, o padrão: a API do Gemini, paga em dólares pela sua chave do Gemini.
- **Plano Google AI**: a cota do seu plano, pela linha de comando do Antigravity do cartão. Pode ser escolhido depois que a caixa dos termos é marcada e um **Conferir** passa; até lá o campo avisa.

A escolha fica guardada quando o Bardo reinicia, e a chave continua salva nos dois casos. Com o plano primeiro:

- os textos de um modelo principal são escritos pelo plano, com ou sem chave do Gemini salva: ideias, roteiros, planos de cena, o chat da cena, conferências, títulos e traduções;
- imagens, vozes, transcrição e música do Google sempre usam a chave do Gemini: o plano escreve só texto;
- um pedido que leva imagens, ou que pede um modelo que o seu plano não lista (o modelo rápido, quando o programa não lista nenhum, como hoje: o Pergunte ao Bardo no modelo rápido e a revisão de mídia o usam), é um pedido que o plano **não aceita**: nada é enviado, e ele vai para a sua chave pelas mesmas regras de um limite do plano (veja [Quando uma rota não puder pagar](#switches));
- antes da primeira execução de cada sessão o Bardo confere o programa de novo. Se a conferência não passar, a tarefa para com o motivo do cartão e nada é enviado;
- cada execução só envia o pedido depois que o programa mostrou todas as ferramentas negadas, e o Bardo para uma execução em que uma ferramenta rodou mesmo assim, não usa nada dela e não usa mais o plano até um novo **Conferir** passar;
- no máximo duas execuções no plano rodam ao mesmo tempo; cancelar uma tarefa encerra a execução dela e todo programa que a execução abriu;
- em [Custos](bardo:go/costs), as execuções no plano não custam nada em dólares; abaixo do total do mês, uma linha diz quantas rodaram e quanto o mesmo texto custaria pelos preços da API do Gemini;
- cada execução fica nas conversas guardadas do Antigravity, como [O que os termos do Google dizem](#terms) explica;
- o Bardo só troca de rota sozinho onde você ligou uma [troca](#switches); sem isso, uma tarefa parada pela cota do plano avisa e oferece a sua chave para aquela tarefa.

Desmarcar a caixa dos termos põe a chave do Gemini primeiro de novo e desliga a troca para o plano.

<a id="switches"></a>
## Quando uma rota não puder pagar

Abaixo da **Rota do Google**, **Quando uma rota não puder pagar** tem duas trocas, uma para cada direção. As duas ficam desligadas até você ligar, e uma não depende da outra:

- **Quando o limite do plano for atingido, usar a chave do Gemini**: um pedido que o seu plano recusa, ou não aceita, vai para a sua chave do Gemini, pago em dólares. Antes o Bardo faz a estimativa de preço e a checagem de orçamento de sempre; se o orçamento não cobrir, a tarefa para e diz o motivo.
- **Quando o crédito da chave do Gemini acabar, usar o plano Google AI**: um pedido que a API do Gemini recusa porque o crédito pré-pago da sua chave acabou é escrito no seu plano, sem cobrança em dólares. O plano precisa estar pronto como para a rota.

Uma troca só move um pedido que foi **recusado**: sem texto escrito e sem cobrança. Uma resposta que se perdeu no caminho, ou que a cota cortou depois de vir texto, nunca é pedida de novo na outra rota. A troca vale para aquele pedido e para o resto da tarefa dele; a próxima tarefa começa de novo na primeira rota. Um **limite de requisições** da API do Gemini, ou a cota diária de pedidos dela, nunca troca de rota: ele passa sozinho.

Com a troca desligada, o Bardo não muda de rota naquela direção. A tarefa para, a linha dela no [painel de tarefas](jobs.md#retry) diz o que a parou, e ela oferece:

- na cota do plano: **Usar a chave do Gemini nesta tarefa**, com o preço quando o Bardo consegue calcular, e **Tentar de novo depois da renovação**, que repete a tarefa no plano depois que a cota renova (na hora, quando o programa não disse quando);
- num pedido que o plano não aceita: **Usar a chave do Gemini nesta tarefa**;
- quando o crédito da chave do Gemini acabou: **Usar o plano Google AI nesta tarefa**.

Cada botão move só aquela tarefa. Quando a cota do plano para uma execução, o Bardo lê a cota de novo, e o cartão mostra o que sobrou e quando renova.

<a id="terms"></a>
## O que os termos do Google dizem

Leia isto antes de marcar a caixa. Os termos do Antigravity (antigravity.google/terms) permitem rodar a linha de comando sem modificações no modo headless, inclusive chamando-a a partir de outro programa. Eles proíbem usar o login dela em outro lugar, modificar ou contornar o programa e transformá-lo num proxy bruto de modelo para o loop de agente ou o backend de inferência de outro programa.

O Bardo roda o seu próprio programa, sem modificações, uma vez por pedido de texto, com todas as ferramentas negadas, só para você. Essa é a leitura do Bardo, não a palavra do Google: o Google poderia entender esse uso como um backend de inferência. Se entender, o que está em jogo é o seu acesso ao Antigravity, que o Google pode suspender com possibilidade de recurso; os termos dizem que o resto da sua conta Google não é afetado. A sua chave do Gemini continua sempre como o outro caminho.

O que o Bardo envia é uma Interação do Antigravity. O Google pode usá-la para melhorar os produtos dele, e funcionários e prestadores podem lê-la, a menos que você tenha mudado isso nas configurações do Antigravity. Cada execução também fica nas conversas salvas do Antigravity (`agy conversations list` mostra, `agy conversations clean` apaga). Não envie o que você não gostaria que um revisor visse.

Isto vale para contas Google pessoais. Com uma conta de empresa (Gemini para empresas) ou do Google Cloud valem outros termos: leia-os antes.

Marque **Li isto e quero que o Bardo use o meu plano Google AI** para seguir. O Bardo guarda o dia em que você marcou; desmarque para o Bardo parar de usar o plano.

<a id="install"></a>
## Instalar a linha de comando do Antigravity

1. Abra o **PowerShell**.
2. Instale a linha de comando com o comando da página de download do Google ([antigravity.google/download](https://antigravity.google/download)). Ela coloca o `agy.exe` em `%LOCALAPPDATA%\agy\bin`.
3. Rode `agy --version`. O Bardo precisa da versão **1.5.22** ou mais nova; numa mais antiga, rode `agy update`.
4. No Bardo, abra [Configurações › Chaves e planos](bardo:go/settings/keys): o campo **Plano Google AI** diz onde encontrou o programa.

O Bardo procura no `PATH` e em `%LOCALAPPDATA%\agy\bin` e usa o primeiro `agy.exe` que encontrar.

<a id="sign-in"></a>
## Entrar no seu plano

1. No terminal, rode `agy`.
2. Entre com a conta Google do seu plano no navegador que abrir.
3. Feche o `agy` (**Ctrl+C**).
4. De volta ao Bardo, marque a caixa em [O que os termos do Google dizem](#terms) e clique em **Conferir** no campo **Plano Google AI**. Ele diz *Conferido* quando uma execução mínima respondeu pelo seu plano.

Entre com a sua conta Google, não com um projeto do Google Cloud: com um projeto, as execuções seriam cobradas nele e o Bardo não usa o programa.
