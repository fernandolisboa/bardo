---
id: google-plan
title: Usar o seu plano Google AI
group: getting-started
---

# Usar o seu plano Google AI

Se você paga um plano Google AI (Pro ou Ultra), o uso incluído nele pode pagar os textos do Google no lugar da sua [chave do Gemini](api-keys.md#providers). O Bardo chega ao plano só pela **linha de comando do Antigravity** (`agy`), o programa do próprio Google, instalado e com login feito por você neste computador. O Bardo nunca faz login por você, nunca lê o login do programa e nunca muda as configurações dele: ele encontra o programa, verifica-o e o roda como você poderia rodar num terminal.

Isto é opcional e vem com um risco que você deve ler antes: veja [O que os termos do Google dizem](#terms). Nesta versão o Bardo encontra e verifica o plano; a sua chave do Gemini continua pagando os textos do Google.

<a id="card"></a>
## O cartão do plano Google AI

Em [Configurações › Chaves de API](bardo:go/settings/keys), em **Planos com login**, o campo **Plano Google AI** ([mostrar](bardo:show/settings/keys#google-plan-card)) mostra:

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
4. No Bardo, abra [Configurações › Chaves de API](bardo:go/settings/keys): o campo **Plano Google AI** diz onde encontrou o programa.

O Bardo procura no `PATH` e em `%LOCALAPPDATA%\agy\bin` e usa o primeiro `agy.exe` que encontrar.

<a id="sign-in"></a>
## Entrar no seu plano

1. No terminal, rode `agy`.
2. Entre com a conta Google do seu plano no navegador que abrir.
3. Feche o `agy` (**Ctrl+C**).
4. De volta ao Bardo, marque a caixa em [O que os termos do Google dizem](#terms) e clique em **Conferir** no campo **Plano Google AI**. Ele diz *Conferido* quando uma execução mínima respondeu pelo seu plano.

Entre com a sua conta Google, não com um projeto do Google Cloud: com um projeto, as execuções seriam cobradas nele e o Bardo não usa o programa.
