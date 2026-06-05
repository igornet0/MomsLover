# proxy-agent (alias: moms)

Reverse proxy на Rust с логированием запросов и ответов (см. [PLAN.md](../PLAN.md)).

## Сборка

```bash
cargo build --release
# Linux ARM64/AMD64
make -f ../Makefile.build linux-arm64
# Архив для деплоя: ../dist/linux-arm64.tar.gz
```

## Запуск агента

```bash
proxy-agent run \
  --listen 127.0.0.1:7070 \
  --upstream http://127.0.0.1:8080 \
  --log-file /var/log/proxy.log
```

Без подкоманды `run` — те же флаги (обратная совместимость):

```bash
proxy-agent --listen 127.0.0.1:7070 --upstream http://127.0.0.1:8080
```

Лог по умолчанию: `proxy-agent.log`. В stdout: `--log-file -`.

## Подключение домена в nginx

```bash
# Сначала dry-run
proxy-agent nginx example.com --dry-run

# Патч + nginx -t + reload
proxy-agent nginx example.com

# Алиас бинарника (clap): moms nginx example.com
```

Ищет конфиг в `/etc/nginx/sites-enabled`, `sites-available`, `conf.d`.  
Вставляет `proxy_pass http://127.0.0.1:7070` в `location /` (маркеры `# proxy-agent:begin`).

| Флаг | Описание |
|------|----------|
| `--proxy-port` | порт агента (default `7070`) |
| `--nginx-root` | корень nginx (default `/etc/nginx`) |
| `--dry-run` | показать diff без записи |
| `--no-reload` | не перезагружать nginx |
| `--test-only` | только `nginx -t` |
| `--nginx-bin` | путь к nginx |

Deploy на сервер (каталог [../deploy/](../deploy/)):

```bash
cp dist/linux-arm64/proxy-agent /usr/local/bin/
cp -r deploy/ /opt/proxy-agent/
chmod +x /opt/proxy-agent/run.sh
cp /opt/proxy-agent/run.conf.example /opt/proxy-agent/run.conf   # при необходимости

tar -xzf linux-arm64.tar.gz
cd linux-arm64
chmod +x run.sh install.sh proxy-agent
sudo ./install.sh          # → /usr/local/bin/proxy-agent
./run.sh start
./run.sh status
```

`install.sh` копирует бинарник в `/usr/local/bin` и прописывает путь в `run.conf`.
Без install — используется `./proxy-agent` рядом с `run.sh`.

Альтернатива: [proxy-agent.service.example](../deploy/proxy-agent.service.example) (systemd).

### Цепочка на сервере

```text
Клиент → nginx :443/:80 → proxy-agent :7070 → nginx internal :8080 → приложения
```

1. Запустить `proxy-agent run` (см. [proxy-agent.service.example](../deploy/proxy-agent.service.example)).
2. Для каждого домена: `proxy-agent nginx <domain>`.
3. Убедиться, что клиенты **не** ходят в приложения в обход nginx.

## Формат лога

```
2025-01-20T14:35:12.123Z 192.168.1.10 : GET /api/users
2025-01-20T14:35:12.456Z 192.168.1.10 : GET /api/users {"users":[]} 200
```

## Модули

| Модуль | Назначение |
|--------|------------|
| `config` | CLI: `run`, `nginx` |
| `server` | TCP listener, graceful shutdown |
| `proxy` | HTTP-клиент к upstream |
| `logger` | Формат лога |
| `nginx` | Поиск и патч конфигов nginx |
| `client_ip` | X-Forwarded-For / X-Real-IP |

## Тесты

```bash
cargo test
```

## Диагностика на сервере

```bash
sh ../scripts/check-proxy-agent.sh ./proxy-agent
pgrep -a proxy-agent
ss -tlnp | grep 7070
tail -f /var/log/proxy.log
```
