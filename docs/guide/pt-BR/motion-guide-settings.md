---
id: motion-guide-settings
title: Guias de movimento
group: reference
place: settings/motion-guides
tour: motion-guide-settings
---

# Guias de movimento

Um guia de movimento é um esboço simples e animado de uma cena: formas chapadas, uma luz e uma câmera, desenhadas a partir de uma descrição curta e enviadas com o pedido de clipe da cena, para que o modelo de clipe siga o movimento e o enquadramento dele. [Configurações › Guias de movimento](bardo:go/settings/motion-guides) guarda quais renderizadores desenham guias e qual desenha por padrão. Desenhar um guia é grátis: roda neste computador e não precisa de chave. Uma cena cria o guia dela em [Guia de movimento](clips.md#motion-guide). [Mostre para mim](bardo:tour/motion-guide-settings).

<a id="renderers"></a>
## Os renderizadores

Os dois renderizadores leem o mesmo guia e desenham os mesmos quadros onde os dois conseguem; a diferença é o que cada um consegue desenhar.

- **Guia de movimento (Rust)**: a versão do próprio Bardo. Desenha em qualquer tamanho de quadro, na placa de vídeo, ou no processador quando não há uma.
- **Guia de movimento (C++)**: o motor de referência como ele é. Desenha só em 1920 × 1080, então serve para vídeos na horizontal.

**Oferecer este renderizador** liga ou desliga cada um; cada um mostra **Ligado** ou **Desligado** ao lado do nome. Um renderizador que esta cópia do Bardo não tem aparece como **Não está neste computador**: nenhum guia pode ser desenhado com ele, e nenhum outro entra no lugar dele. Os dois começam ligados.

Com os dois desligados, guias de movimento não são oferecidos em lugar nenhum, e a aba diz isso.

<a id="default"></a>
## O renderizador padrão

**Renderizador padrão** desenha todo guia, a menos que você escolha outro para ele: **Rust**, **C++** ou **Perguntar toda vez**. **Perguntar toda vez** só aparece com os dois renderizadores ligados. O Rust é o padrão até você mudar. Desligar o renderizador padrão torna padrão o que continua ligado, e a página mostra isso na hora; ligá-lo de novo não o torna padrão outra vez. Se esta cópia do Bardo não tem o renderizador padrão, um aviso sob **Renderizador padrão** diz isso: guias desenhados com ele falham até você escolher outro, e nenhum entra no lugar sozinho.

Um vídeo pode ter o seu próprio padrão entre os renderizadores ligados, em [Modelos](projects.md#models) nas configurações dele.

Os renderizadores e o padrão vão no [arquivo de configurações](backup.md#settings-file) e em todo backup.
