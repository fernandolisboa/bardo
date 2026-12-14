---
id: chatgpt-plan
title: Usar o seu plano do ChatGPT
group: getting-started
---

# Usar o seu plano do ChatGPT

Se você paga um plano do ChatGPT, o uso incluído nele pode pagar o texto que a OpenAI escreve para o Bardo, em vez de dólares de uma [chave da OpenAI](api-keys.md#providers). O Bardo faz login no plano pelo **Sign in with ChatGPT** da própria OpenAI, no seu navegador: você digita a senha na OpenAI, nunca no Bardo. O plano escreve só texto: imagens, vozes e pesquisas continuam com os seus próprios provedores.

<a id="sign-in"></a>
## Fazer login

Em [Configurações › Chaves de API](bardo:go/settings/keys), em **Planos com login**, o campo **Plano do ChatGPT** tem **Fazer login**:

1. Clique em **Fazer login**. O navegador abre a página de login da OpenAI.
2. Entre na conta do ChatGPT cujo plano deve pagar e escolha **Permitir** para tudo o que o Bardo pede. O Bardo precisa do uso do seu plano; sem ele, nada é guardado e o campo avisa.
3. Volte ao Bardo. O campo mostra **Login como** a sua conta.

O login fica no Gerenciador de Credenciais do Windows, nunca no banco de dados do Bardo, na exportação das configurações, em um backup, no diagnóstico ou em um log. O Bardo o renova sozinho enquanto você usa. Para usar outra conta, encerre o login primeiro.

<a id="check"></a>
## Verificar

**Verificar** pergunta à OpenAI quais modelos o plano oferece e envia um pedido mínimo (uma resposta de uma palavra), para você saber que o plano responde antes que algo dependa dele. Quando o Bardo abre, ele só lê os modelos, o que não usa nada do plano. Se a OpenAI não aceitar mais o login, o campo pede para **Fazer login de novo**.

<a id="on-its-own"></a>
## Trabalho que o Bardo faz sozinho

**Deixar o Bardo usar este plano enquanto trabalha sozinho** começa desligado. Desligado, o plano é usado só no trabalho que você inicia ou continua. Ligado, ele também é usado nos passos seguintes do modo adiantar, em tarefas retomadas depois de reiniciar e pelo agente em segundo plano. A OpenAI pede o seu sim para isso, então o Bardo nunca liga sozinho.

<a id="sign-out"></a>
## Encerrar login

**Encerrar login** remove o login deste computador e pede à OpenAI que o encerre. Se a OpenAI não responder, o Bardo encerra o login aqui mesmo assim e avisa: então abra as configurações do ChatGPT e desconecte o Bardo dos seus apps conectados.
