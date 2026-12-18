---
id: chatgpt-plan
title: Usar o seu plano do ChatGPT
group: getting-started
---

# Usar o seu plano do ChatGPT

Se você paga um plano do ChatGPT, o uso incluído nele pode pagar o texto que a OpenAI escreve para o Bardo, em vez de dólares de uma [chave da OpenAI](api-keys.md#providers). O Bardo faz login no plano pelo **Entrar com o ChatGPT** da própria OpenAI, no seu navegador: você digita a senha na OpenAI, nunca no Bardo. O plano escreve só texto: imagens, vozes e pesquisas continuam com os seus próprios provedores.

<a id="sign-in"></a>
## Fazer login

Em [Configurações › Chaves de API](bardo:go/settings/keys), em **Planos com login**, o campo **Plano do ChatGPT** ([mostrar](bardo:show/settings/keys#chatgpt-plan-card)) tem **Fazer login**:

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

<a id="route"></a>
## A rota da OpenAI

Em [Configurações › Chaves de API](bardo:go/settings/keys), abaixo dos planos, **Rota da OpenAI** ([mostrar](bardo:show/settings/keys#openai-route)) diz por onde vai o texto do Bardo quando a OpenAI escreve (o provedor de texto escolhido em [quem faz o trabalho de IA](ai-providers.md#text)):

- **Chave de API**, o padrão: a API da OpenAI, paga em dólares pela sua chave da OpenAI.
- **Plano do ChatGPT**: o uso do seu plano, sem cobrança no Bardo. Ele pode ser escolhido depois do login; até lá o campo avisa.

A escolha fica guardada quando o Bardo reinicia, e a chave continua salva de qualquer jeito. Com o plano primeiro:

- todo recurso de texto escreve no plano com o seu modelo principal: ideias, roteiros, planos de cena, o chat da cena, conferências, títulos, traduções e o Pergunte ao Bardo;
- as respostas que o Bardo pede num formato definido (JSON) também vão para o plano. Se o plano não aceitar uma, a tarefa para e avisa, como num limite do plano abaixo;
- a pesquisa na web continua usando a chave de API da OpenAI, paga em dólares, e precisa de uma salva: o plano não aceita os limites que uma pesquisa precisa seguir;
- em [Custos](bardo:go/costs), as execuções no plano não custam dólares; abaixo do total do mês, uma linha diz quantas rodaram e quanto o mesmo texto custaria na API;
- o Bardo só troca de rota sozinho onde você ligou uma [troca](#switches).

<a id="switches"></a>
## Quando uma rota não puder pagar

Abaixo de **Rota da OpenAI**, **Quando uma rota não puder pagar** tem duas trocas. As duas ficam desligadas até você ligar:

- **Quando o limite do plano for atingido, usar a chave de API**: um pedido que o seu plano recusa (o limite de uso, ou um pedido que ele não aceita) vai para a sua chave da OpenAI, pago em dólares, depois da estimativa de preço e da checagem de orçamento de sempre. Se o orçamento não cobrir, a tarefa para e diz por quê.
- **Quando os créditos da API acabarem, usar o plano do ChatGPT**: um pedido que a API recusa porque os seus créditos ou o limite de gasto acabaram é escrito no seu plano.

A troca só move um pedido que foi **recusado**: nada escrito e nada cobrado. Ela vale para esse pedido e o resto da tarefa dele; a próxima tarefa começa de novo na primeira rota. Um **limite de requisições** nunca troca de rota.

<a id="limit"></a>
## Quando o limite do plano for atingido

A OpenAI não diz quando o limite de um plano do ChatGPT renova. Com a troca desligada, uma tarefa parada pelo limite avisa no [painel de tarefas](jobs.md#retry) e oferece **Usar a chave de API nesta tarefa** e **Ver o uso do ChatGPT**, que abre a página da OpenAI sobre usar o seu plano em outros apps. O seu uso fica em **Configurações › Uso** no ChatGPT. Rode a tarefa de novo quando o plano tiver folga.

Uma tarefa que você não começou nem continuou (uma retomada depois de reiniciar) não vai para o plano a menos que [Trabalho que o Bardo faz sozinho](#on-its-own) esteja ligado. Ela para sem nada enviado e sem nada passado para a sua chave, e oferece **Permitir e tentar de novo**, que liga essa opção e roda a tarefa de novo.

<a id="sign-out"></a>
## Encerrar login

**Encerrar login** remove o login deste computador e pede à OpenAI que o encerre. Se a OpenAI não responder, o Bardo encerra o login aqui mesmo assim e avisa: então abra as configurações do ChatGPT e desconecte o Bardo dos seus apps conectados.
