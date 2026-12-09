# Điều tra đầu tiên với MemeTrail

MemeTrail đọc lại quan sát thị trường từ CoinGecko, so sánh các pool Solana và
kiểm tra bằng chứng từng sự kiện. Bạn không cần tài khoản hoặc ví. Ứng dụng không
giao dịch và không dự đoán giá.

## Bắt đầu

1. Mở website do chủ dự án cung cấp. Bản riêng hiện dùng
   http://127.0.0.1:38110/ qua SSH forward.
2. Tại **Start with a token**, nhập tên, ticker hoặc mint rồi bấm **Search tokens**.
   Đối chiếu **mint đầy đủ**: hai token có thể trùng tên. Discovery chỉ trả trang
   đầu, tối đa20 pool; ranking hiện tại không phải thứ hạng lịch sử hay đánh giá an toàn.
3. Bấm **Investigate** ở token đã đối chiếu. Mặc định mở24 giờ UTC đã đóng.
4. Bấm **Window · UTC** để chọn lại mốc/thời lượng:1–24 giờ trong180 ngày gần nhất,
   kết thúc ở đầu giờ UTC. Ví dụ:08/12/2026,01:00 UTC,6 giờ. Không nhập giờ Việt Nam
   vào trường ghi UTC.

Nếu biết mint, mở **Already have a mint? Choose a UTC window** để tra trực tiếp.
Pool để trống được chọn từ catalog nguồn; đọc tên pool đang được chọn.

## Đọc coverage trước biểu đồ

- **6/6 hours** nghĩa là có đủ sáu nến giờ; không nói mẫu giao dịch là đầy đủ.
- Nến thiếu thành khoảng trống. Không có quan sát không nghĩa là giá/volume bằng0.
- Buy/sell và giao dịch lớn dựa trên mẫu tối đa200 giao dịch được trả về, không phải
  toàn bộ luồng lệnh thị trường.
- Volume spike cần baseline12 giờ liên tiếp trước đó. Baseline thiếu hoặc bằng0
  là chưa đánh giá, không phải bằng chứng không có bất thường.
- **Investigation overview** liên kết nhận xét về quan sát trở lại nguồn. Nó không
  xác định nguyên nhân biến động, danh tính trader hay tín hiệu mua/bán.

Mở **How to read this investigation** khi cần giải thích nhãn.

## Kiểm tra sự kiện

Bấm sự kiện timeline hoặc marker biểu đồ. Inspector hiển thị giờ UTC, giá trị
nguồn/công thức, event ID và report hash. Bấm nút kiểm tra rồi đọc từng trường:

- **Calculation checked · source observations**: công thức trên dữ liệu nguồn;
  không phải bằng chứng on-chain cho biến động giá.
- **Transaction context checked**: finalized transaction, thời gian, mint/pool
  context và các transfer/amount được hỗ trợ.
- **Unverified**, **Unavailable**, **Mismatch** giữ nguyên ý nghĩa riêng từng trường.
  Context đạt không xác minh định giá USD hay instruction swap cụ thể.

Thấy **Reload this report**: báo cáo đã đổi/hết cache. Tải lại, đọc bằng chứng mới
rồi kiểm tra; không dùng kết quả hash cũ cho báo cáo mới.

## So sánh cùng mốc điều tra

Bấm **Compare pools**, chọn2–3 pool khác nhau của cùng mint rồi bấm **Compare pools**
trong hộp chọn. Giữ cùng cửa sổ UTC.

Đọc coverage, lỗi và thời gian fetch của từng pool. Pool có1/6 giờ dữ liệu không
trở thành đầy đủ nhờ pool khác có6/6 giờ. Chênh lệch quan sát không phải spread có
thể thực thi. **Inspect pool** mở riêng một pool.

Trong inspector, **Investigate around this event** ghim timestamp và mở vùng
thời gian quanh sự kiện. Đổi pool giữ mốc điều tra; dữ liệu thiếu/verification của
pool cũ không được chuyển sang pool mới.

## Lưu để xem lại

- **Share** tạo URL chứa mint, pool, cửa sổ và hash tham chiếu. Mở lại sẽ tra nguồn,
  không phải snapshot dữ liệu đóng băng.
- **Export** tải receipt gồm kết quả suy ra, coverage và tham chiếu, không dump
  toàn bộ nến/giao dịch.
- Lịch sử trình duyệt giữ tối đa20 tham chiếu của thiết bị đó, có thể xóa; không
  có tài khoản hay đồng bộ lịch sử phía server.

429: chờ một phút hoặc đến khi quota/nguồn phục hồi.503: giữ mint/pool/thời gian
và thử lại sau; live mode không thay dữ liệu mẫu vào kết quả.
Nguồn thị trường:CoinGecko. Giao dịch:Solana Mainnet RPC, chỉ đọc.
