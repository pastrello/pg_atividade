# Estado do projeto

Versão 0.2.2 candidata; repositório pastrello/pg_atividade.

0.1.0, 0.1.1 e 0.2.0: CI Windows/SQL 13–18 concluída com sucesso (runs 45890967866, 45895873059, 45898400611). Usuário confirmou funcionamento e testes da 0.2.0. PRs #1–#3 consolidadas. Não certifica operações privilegiadas nem todos os cenários de carga.

0.2.1: ícone original azul/verde (assets/icon.svg e build.rs), ICO multirresolução embutido no EXE e ícone de janela. winresource é dependência exclusiva de build; não exige agente/SSH/extensão. Cache de filtragem e ordenação por snapshot imutável e parâmetros, preparação única da consulta de atividade por conexão, menos clones de baseline e timer visual menos frequente. Mesmos intervalos de coleta SQL, formato de perfil e proteções administrativas. CI 46349812963 concluída com sucesso e funcionamento confirmado pelo usuário; PR #4 consolidada. Ganhos não medidos. Cargo.lock e auditoria de dependências pendentes.

0.2.2: duração da coluna Consulta em hh:mm:ss, horas acumuladas, tooltip decimal, sem alteração de filtros ou SQL. Instalador Inno Setup 6 por usuário, caminho separado dos dados, atalhos, desinstalador e AppId fixo; CI prevê smoke test de instalação/reinstalação/desinstalação, dois artifacts separados e SHA-256. Sem assinatura digital. CI e validação prática pendentes; atualização entre versões diferentes ainda não validada.
