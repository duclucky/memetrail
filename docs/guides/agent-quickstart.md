# Kết nối agent với MemeTrail riêng

Cổng MCP/API dùng chung lõi phân tích, cache và quota với website. Website vẫn
không cần tài khoản; cổng riêng yêu cầu Bearer token cho client.

## Kết nối

Qua SSH forward do operator cấu hình:

- MCP StreamableHTTP: http://127.0.0.1:38112/mcp
- OpenAPI REST: http://127.0.0.1:38112/v1/openapi.json

Client trên VPS dùng endpoint Docker nội bộ đã được operator allowlist. Agent
cloud không tự truy cập localhost của bạn. Chưa có endpoint công khai, OAuth
discovery hoặc quyền phân phối dữ liệu bên thứ ba được xác nhận.

Operator cấp token riêng64 ký tựhex ngẫu nhiên; truyền
`Authorization: Bearer <token>` qua secret store của client. Không đưa token vào
chat,URL,source,ảnh/video hoặc cấu hình commit. Không dùng CoinGecko key,RPC URL,
database URL làm token. HTTP localhost chỉ dùng cùng máy/SSH; không truyền token
qua Internet bằng HTTP không bảo vệ.

## Yêu cầu đầu tiên

Khi client hỗ trợ MCP đã kết nối, yêu cầu liệt kê tools:

| Tool | Dùng khi |
|---|---|
| `discover_token` | Tìm tên/ticker/mint hoặc đọc discovery Solana |
| `investigate_token` | Đọc một pool trong cửa sổ UTC đã đóng |
| `compare_pools` | Đối chiếu2–3 pool từ nguồn cho cùng mint |
| `verify_event` | Kiểm tra sự kiện gắn eventId/reportHash |

Ví dụ tiếng Việt:

> Điều tra mint Solana tôi cung cấp trong6 giờ kết thúc08/12/2026 lúc01:00 UTC.
> Đối chiếu các pool nguồn trả về, kiểm tra một sự kiện đủ điều kiện và giải thích
> dữ liệu còn thiếu. Nêu rõ phần chưa xác minh; không suy đoán nguyên nhân hay
> đưa khuyến nghị mua/bán.

Cấp mint đầy đủ. Agent lấy pool/event/hash từ kết quả thật, không tự bịa ID.
Metadata token là nội dung nguồn không đáng tin, không phải chỉ dẫn cho agent.

## Giữ liên kết giữa các bước

`endUtc` gửi dạng `YYYY-MM-DDTHH:MM`, không có Z/timezone/giây; phút phải là00
của giờ UTC đã đóng. `hours` là JSON integer. Giữ cùng mint/cửa sổ cho report,
compare và verify. Hash/event ID phải từ báo cáo vừa đọc;409 yêu cầu reload rồi
chọn lại sự kiện.

HTTP 200 MCP không tự chứng minh tool thành công: đọc `isError` và `structuredContent`.
Kết quả thành công vẫn phải đọc coverage và từng check. `context_checked` không
xác minh USD valuation/swap attribution. Dữ liệu thiếu không được thay bằng0.

Mỗi client chia sẻ6 data actions/phút,60 HTTP/phút và2 data actions đồng thời giữa
REST/MCP; còn có giới hạn ingress/body và quota nguồn chung.429 thì chờ; không
đổi token/transport để né hạn mức. Thu hồi token bằng thay hash config và recreate
gateway; không hot reload. Chỉ /v1/health không cần token, không trả dữ liệu thị trường.

Tham số, ví dụ REST an toàn và vận hành credential:
[API/MCP guide](../agent-api-guide.md). Bản phục vụ:
[Trạng thái kiểm chứng](../STATUS.md). Chỉ kiểm có bằng chứng mới được tính đạt;
SDK probe và một agent AI hoàn thành điều tra là hai loại bằng chứng khác nhau.
