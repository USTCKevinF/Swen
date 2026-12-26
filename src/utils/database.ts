import Database from '@tauri-apps/plugin-sql';

// 聊天历史记录接口
export interface ChatHistory {
  id?: number;
  content: string;
  response: string;
  model: string;
  timestamp?: string;
}

// 配置窗口和聊天组件都可能在初始化完成前查询或保存。
let opening: Promise<Database> | undefined;
export function initDatabase(): Promise<Database> {
  return opening ??= Database.load('sqlite:chat_history.db').then(async db => {
    await db.execute(
      'CREATE TABLE IF NOT EXISTS chat_history (' +
      'id INTEGER PRIMARY KEY AUTOINCREMENT, content TEXT NOT NULL, ' +
      'response TEXT NOT NULL, model TEXT NOT NULL, timestamp TEXT DEFAULT CURRENT_TIMESTAMP)'
    );
    return db;
  }).catch(error => {
    opening = undefined;
    throw error;
  });
}

export async function saveChatHistory(history: ChatHistory): Promise<number> {
  const db = await initDatabase();
  const values = [history.content, history.response, history.model, history.timestamp ?? new Date().toISOString()];
  if (history.id !== undefined) {
    // 用户主动删除了本会话时，不重新写入已清除的记录。
    await db.execute(
      'UPDATE chat_history SET content=$1, response=$2, model=$3, timestamp=$4 WHERE id=$5',
      [...values, history.id]
    );
    return history.id;
  }
  const { lastInsertId } = await db.execute(
    'INSERT INTO chat_history (content, response, model, timestamp) VALUES ($1, $2, $3, $4)',
    values
  );
  if (lastInsertId == null) throw new Error('未能获取会话编号');
  return lastInsertId;
}

export async function getAllChatHistory(): Promise<ChatHistory[]> {
  const db = await initDatabase();
  return db.select('SELECT * FROM chat_history ORDER BY timestamp DESC, id DESC');
}

export async function getPaginatedChatHistory(page: number, pageSize: number) {
  const db = await initDatabase();
  const data = await db.select<ChatHistory[]>(
    'SELECT * FROM chat_history ORDER BY timestamp DESC, id DESC LIMIT $1 OFFSET $2',
    [pageSize, (page - 1) * pageSize]
  );
  const [count] = await db.select<{ total: number }[]>('SELECT COUNT(*) as total FROM chat_history');
  return {data, total: count.total};
}

// 删除聊天历史
export async function deleteChatHistory(id: number): Promise<boolean> {
  try {
    const db = await initDatabase();
    
    await db.execute(
      'DELETE FROM chat_history WHERE id = $1',
      [id]
    );
    return true;
  } catch (error) {
    console.error('删除聊天历史失败:', error);
    return false;
  }
}

// 清空所有聊天历史
export async function clearAllChatHistory(): Promise<boolean> {
  try {
    const db = await initDatabase();
    
    await db.execute('DELETE FROM chat_history');
    return true;
  } catch (error) {
    console.error('清空聊天历史失败:', error);
    return false;
  }
}

// 提取标题函数，从内容中提取前20个字符作为标题
export function extractTitle(content: string): string {
  const trimmed = content.trim();
  return trimmed.length > 20 ? trimmed.substring(0, 20) + '...' : trimmed;
} 