---
id: project-keys
title: As chaves próprias de um projeto
group: reference
place: settings/project
tour: project-keys
---

# As chaves próprias de um projeto

[Configurações › Este projeto](bardo:go/settings/project) dá ao projeto aberto uma chave de API própria para um provedor, e um orçamento mensal para o que essa chave paga. **Chaves e orçamentos…** no [seletor de projetos](your-projects.md#switcher) também abre a página. [Mostre para mim](bardo:tour/project-keys).

<a id="own-keys"></a>
## Chaves próprias

As chaves são listadas como em [Configurações › Chaves e planos](api-keys.md): cada provedor é uma linha, com o nome, para que serve, se o projeto usa a chave do app ou uma própria, e um botão. **Adicionar**, ou **Alterar** quando o projeto já tem uma, abre o campo na linha, com o que a chave precisa, o teste e o [orçamento](#budgets) dela; **Fechar**, ou Esc, guarda. Uma linha fica aberta por vez.

Enquanto a linha diz **Usa a chave do app**, o trabalho do projeto chama o provedor com a chave de Chaves e planos, como antes. Salvar uma chave aqui muda a linha para **Chave própria** e faz toda chamada deste projeto usá-la: as etapas que você inicia nos vídeos dele, os visuais dos narradores, os produtos e o mundo dele, e os trabalhos que o [agente em segundo plano](background-agent.md) roda para ele. Um trabalho enfileirado antes de você salvar a chave usa a chave nova quando roda.

A chave fica no Gerenciador de Credenciais do Windows, só para este projeto, nunca no banco de dados do Bardo, e a linha aberta mostra só os últimos caracteres. **Testar chave** confere a chave com o provedor, **Trocar chave** salva outra e **Remover**, também na linha aberta, volta para a chave do app. Quando este computador não consegue ler uma chave salva (depois de uma [restauração](backup.md#restore), por exemplo), a linha avisa, aberta ou fechada, e o trabalho do projeto com aquele provedor para até você salvá-la de novo: o Bardo nunca passa para a chave do app sem avisar.

O trabalho fora de um projeto (um vídeo avulso, um narrador ou produto global) sempre usa as chaves do app.

<a id="budgets"></a>
## Orçamentos

Um provedor com chave própria do projeto pode ter um orçamento mensal próprio, definido na linha da chave. O que essa chave paga conta só nele, nunca no orçamento do app para o provedor, e o orçamento do app conta só o que a chave do app paga. Como nos orçamentos do app ([Custos](costs.md#budgets)), o Bardo pergunta antes de uma etapa que passaria do orçamento do projeto. Remover a chave remove o orçamento junto. Um orçamento digitado espera na linha dele enquanto você abre o de outro provedor.

[Custos](costs.md#project-keys) mostra as chaves próprias de cada projeto no mês, com o que pagaram contra os orçamentos, e cada chamada registra qual chave pagou.

<a id="leaving"></a>
## O que nunca sai do computador

As chaves de um projeto, como as do app, nunca entram num [pacote de projeto](your-projects.md#export), num arquivo de item ou num [arquivo de configurações](backup.md#settings-file). Excluir o projeto remove as chaves do Gerenciador de Credenciais do Windows. Um backup guarda só a anotação de que o projeto tem uma chave: depois de restaurar em outro computador, a lista de restauração mostra cada uma por projeto e provedor, para salvar de novo ([Dados e chaves](data-and-keys.md#credentials)).
